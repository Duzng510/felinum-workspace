use std::ffi::OsString;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use protocol::Outcome;
use protocol::{HandoffCard, TeamPlanDag};
use runtime::acp::{Decision, PermissionOption};
use runtime::backend;
use runtime::repl;
use runtime::serve::{self, Live};
use runtime::team::{Ledger, read_plan};
use serde_json::Value;
use supervisor::{Lock, Stopped};

const USAGE: &str = r#"felinum-sidecar — drives one external agent over ACP and streams the turn back as NDJSON

usage:
  felinum-sidecar [options] [workspace-dir]

options:
  --backend <name>    which driver to start (default: opencode)
  --program <path>    run the driver from this file instead of searching PATH
  --plan <file>       ask about the handoff plan in this NDJSON file, run the cards it approves
  --serve             read prompts as lines on stdin, write frames to stdout
  -h, --help          show this text

Without --serve the session runs in a terminal: one prompt per line, /quit to leave.
With --serve nobody is there to be asked, so a permission request is declined and a plan is refused."#;

/// What the operator asked the sidecar to do.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    driver: String,
    program: Option<PathBuf>,
    plan: Option<PathBuf>,
    dir: Option<PathBuf>,
    serve: bool,
}

/// Either a session to open or the text to print and leave.
#[derive(Debug)]
enum Request {
    Help,
    Run(Options),
}

/// Read argv. An option this build does not know stops the run before a driver is started: a mistyped flag
/// that quietly fell back to the default would put a session in front of the wrong workspace. The workspace
/// argument keeps its raw bytes, since a directory name is not required to be text a shell can print.
fn parse<I: IntoIterator<Item = OsString>>(argv: I) -> Result<Request, String> {
    let mut argv = argv.into_iter().skip(1);
    let mut options = Options {
        driver: "opencode".to_string(),
        program: None,
        plan: None,
        dir: None,
        serve: false,
    };
    while let Some(arg) = argv.next() {
        let flag = arg.to_string_lossy().to_string();
        if flag == "--help" || flag == "-h" {
            return Ok(Request::Help);
        } else if flag == "--serve" {
            options.serve = true;
        } else if flag == "--backend" {
            let Some(name) = argv.next() else {
                return Err("--backend needs a driver name".to_string());
            };
            options.driver = name.to_string_lossy().trim().to_lowercase().to_string();
            if options.driver.is_empty() {
                return Err("--backend needs a driver name".to_string());
            }
        } else if flag == "--program" {
            let Some(path) = argv.next() else {
                return Err("--program needs a path".to_string());
            };
            options.program = Some(PathBuf::from(path));
        } else if flag == "--plan" {
            let Some(path) = argv.next() else {
                return Err("--plan needs a plan file".to_string());
            };
            if options.plan.is_some() {
                return Err("one --plan per session, given twice".to_string());
            }
            options.plan = Some(PathBuf::from(path));
        } else if flag.starts_with("--") {
            return Err(format!("unknown option {flag}"));
        } else if options.dir.is_some() {
            return Err(format!("one workspace per session, given twice as {flag}"));
        } else {
            options.dir = Some(PathBuf::from(arg));
        }
    }
    Ok(Request::Run(options))
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    let options = match parse(argv) {
        Ok(Request::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(Request::Run(options)) => options,
        Err(message) => {
            let _ = writeln!(io::stderr(), "usage: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match session(&options) {
        // A turn that ended in failure is a run that did not do what it was asked, even though the stream
        // itself closed the way it should have.
        Ok(Outcome::Failed) => ExitCode::FAILURE,
        Ok(_) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(io::stderr(), "refused · {message}");
            ExitCode::FAILURE
        }
    }
}

fn session(options: &Options) -> Result<Outcome, String> {
    if let Some(reason) = needs_a_reader(options) {
        return Err(reason);
    }
    let mut cwd = match &options.dir {
        Some(dir) => dir.clone(),
        None => std::env::current_dir().map_err(|error| error.to_string())?,
    };
    if !cwd.is_absolute() {
        cwd = std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join(cwd);
    }
    // The plan is read while the tree is still untouched: a file that does not read back must not leave a
    // driver running behind a session nobody was asked to approve.
    let handed = match &options.plan {
        Some(path) => Some(load_plan(path)?),
        None => None,
    };
    let backend = backend::resolve(&options.driver, options.program.as_deref())
        .map_err(|error| error.to_string())?;
    let _locks = hold(&cwd)?;
    let mut live = match Live::open(&backend, &cwd) {
        Ok(live) => live,
        Err(error) => {
            let line = repl::refusal_line(&error);
            return Err(line.strip_prefix("refused · ").unwrap_or(&line).to_string());
        }
    };
    let mut last = Outcome::Completed;
    let ran = if options.serve {
        let mut input = BufReader::new(io::stdin());
        let mut output = io::stdout();
        serve::serve(
            &live.stream_open(),
            &mut input,
            &mut output,
            &mut |text, emit| {
                last = match live.run_turn(text, emit, &mut decline) {
                    Ok(outcome) => outcome,
                    Err(_) => Outcome::Failed,
                };
                last
            },
        )
        .map(|_| ())
    } else {
        let mut output = io::stdout();
        writeln!(
            output,
            "{}",
            repl::ready_line(live.report(), live.session())
        )
        .map_err(|error| error.to_string())?;
        output.flush().map_err(|error| error.to_string())?;
        let granted: Vec<String> = live.env_names().map(str::to_string).collect();
        let mut input = BufReader::new(io::stdin());
        let mut turn = |text: &str, emit: runtime::Emit<'_>| match live.run_turn(
            text,
            emit,
            &mut ask_person,
        ) {
            Ok(outcome) => {
                last = outcome;
                Ok(outcome)
            }
            Err(error) => {
                last = Outcome::Failed;
                Err(error.to_string())
            }
        };
        match handed {
            Some((plan, cards)) => {
                let mut ledger = Ledger::new(&plan, &granted);
                repl::run_plan(
                    &mut input,
                    &mut output,
                    &plan,
                    &cards,
                    &mut ledger,
                    &mut turn,
                )
            }
            None => repl::run(&mut input, &mut output, &mut turn),
        }
    };
    let stopped = live.close();
    ran.map_err(|error: io::Error| error.to_string())?;
    match stopped {
        Stopped::Unconfirmed { message } => Err(message),
        _ => Ok(last),
    }
}

/// A plan is run by asking somebody, so a served stream — which has nobody on the other end — is refused at
/// startup rather than declining every handoff in the file without saying so.
fn needs_a_reader(options: &Options) -> Option<String> {
    (options.serve && options.plan.is_some())
        .then(|| "--plan needs a person to answer; --serve has nobody to ask".to_string())
}

/// The plan file, decoded through the same type the gate reads committed frames with. An unreadable path and
/// an unreadable frame are the same refusal: nothing was asked, nothing runs.
fn load_plan(path: &Path) -> Result<(TeamPlanDag, Vec<HandoffCard>), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("{} is not readable: {error}", path.display()))?;
    read_plan(&text, &path.display().to_string())
}

/// One workspace, one sidecar. A second session against the same tree would race the first one's writes, and
/// two sidecars for one user would each hold a driver the other cannot see.
fn hold(cwd: &Path) -> Result<(Lock, Lock), String> {
    let instance = supervisor::instance().map_err(|error| error.to_string())?;
    supervisor::workspace(cwd)
        .map(|workspace| (instance, workspace))
        .map_err(|error| error.to_string())
}

/// Nobody is reading a `--serve` stream to be asked, so a request that needs a person is declined rather than
/// answered on their behalf.
fn decline(_call: &Value, _options: &[PermissionOption]) -> Decision {
    Decision::Deny
}

/// The REPL asks a person, on the terminal's own pipes: the question goes out the error stream so it is read
/// even when the answer stream is redirected, and the reply comes off the same input the prompts do.
fn ask_person(call: &Value, options: &[PermissionOption]) -> Decision {
    let input = io::stdin();
    let mut terminal = io::stderr();
    repl::ask(&mut input.lock(), &mut terminal, call, options).unwrap_or(Decision::Deny)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::*;

    fn argv(parts: &[&str]) -> Vec<OsString> {
        parts.iter().map(|part| OsString::from(*part)).collect()
    }

    fn options(parts: &[&str]) -> Options {
        match parse(argv(parts)) {
            Ok(Request::Run(options)) => options,
            other => panic!("expected options, got {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn a_session_defaults_to_the_one_driver_this_build_speaks_in_the_directory_it_was_started_in() {
        let started = options(&["felinum-sidecar"]);
        assert_eq!(
            started,
            Options {
                driver: "opencode".to_string(),
                program: None,
                plan: None,
                dir: None,
                serve: false,
            }
        );
    }

    #[test]
    fn help_is_printed_and_nothing_else_is_read() {
        for flag in ["--help", "-h"] {
            assert!(
                parse(argv(&["felinum-sidecar", flag])).is_help(),
                "{flag} did not ask for help"
            );
        }
        assert!(
            USAGE.contains("--backend <name>"),
            "the help text does not list the driver switch"
        );
        assert!(
            USAGE.contains("--plan <file>") && USAGE.contains("a plan is refused"),
            "the help text does not say what --plan does: {USAGE}"
        );
    }

    #[test]
    fn an_option_this_build_does_not_know_stops_before_a_driver_starts() {
        for bad in [
            vec!["felinum-sidecar", "--serve2"],
            vec!["felinum-sidecar", "--backend"],
            vec!["felinum-sidecar", "--backend", "  "],
            vec!["felinum-sidecar", "--plan"],
            vec![
                "felinum-sidecar",
                "--plan",
                "one.ndjson",
                "--plan",
                "two.ndjson",
            ],
            vec!["felinum-sidecar", "one", "two"],
        ] {
            let error = parse(argv(&bad)).expect_err("the option list was refused");
            assert!(!error.is_empty(), "a refusal said nothing: {bad:?}");
        }
        assert!(
            parse(argv(&["felinum-sidecar", "--plan"]))
                .expect_err("a plan switch with no file was accepted")
                .contains("--plan"),
            "the refusal did not name the switch"
        );
    }

    #[test]
    fn the_switches_say_which_driver_and_where_it_lives() {
        let started = options(&[
            "felinum-sidecar",
            "--serve",
            "--backend",
            "OpenCode",
            "--program",
            "/somewhere/opencode",
            "--plan",
            "plan.ndjson",
            "repo",
        ]);
        assert_eq!(
            started,
            Options {
                driver: "opencode".to_string(),
                program: Some(PathBuf::from("/somewhere/opencode")),
                plan: Some(PathBuf::from("plan.ndjson")),
                dir: Some(PathBuf::from("repo")),
                serve: true,
            }
        );
    }

    #[test]
    fn a_plan_handed_to_a_served_stream_is_refused_instead_of_declining_every_card() {
        let served = Options {
            driver: "opencode".to_string(),
            program: None,
            plan: Some(PathBuf::from("plan.ndjson")),
            dir: None,
            serve: true,
        };
        let reason = needs_a_reader(&served).expect("a served plan was let through");
        assert!(reason.contains("--serve"), "{reason}");
        for options in [
            Options {
                serve: false,
                ..served
            },
            Options {
                driver: "opencode".to_string(),
                program: None,
                plan: None,
                dir: None,
                serve: true,
            },
        ] {
            assert_eq!(needs_a_reader(&options), None, "{options:?}");
        }
    }

    #[test]
    fn a_plan_that_cannot_be_read_is_refused_by_the_path_it_was_given() {
        let error =
            load_plan(Path::new("nowhere/plan.ndjson")).expect_err("a missing plan was accepted");
        assert!(error.contains("nowhere/plan.ndjson"), "{error}");
        assert!(error.contains("not readable"), "{error}");
        let empty = Path::new("/dev/null");
        assert!(
            load_plan(empty)
                .expect_err("an empty file carried a plan")
                .contains("no team_plan"),
            "an unreadable plan read as an empty one"
        );
    }

    #[test]
    fn a_refused_run_is_the_sentence_the_repl_prints_without_a_second_prefix() {
        let error = serve::OpenError::Refused {
            agent: "Future".to_string(),
            found: Some(9),
        };
        let line = repl::refusal_line(&error);
        assert!(line.starts_with("refused · "), "{line}");
        assert_eq!(
            line.strip_prefix("refused · ").unwrap_or(&line),
            "Future trả về acp/9, bản này nói acp/1 — không gửi prompt nào"
        );
    }

    trait IsHelp {
        fn is_help(&self) -> bool;
    }

    impl IsHelp for Result<Request, String> {
        fn is_help(&self) -> bool {
            matches!(self, Ok(Request::Help))
        }
    }
}

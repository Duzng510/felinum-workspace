//! Repository gate: `verify` prints the verdict contract, `laws` reports each law's state.

mod gate;
mod laws;
mod licences;
mod registry;
mod snapshot;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("verify") => gate::run_and_report(),
        Some("laws") => report_laws(),
        Some(other) => {
            eprintln!("unknown subcommand `{other}`");
            usage();
            ExitCode::FAILURE
        }
        None => {
            usage();
            ExitCode::FAILURE
        }
    }
}

fn report_laws() -> ExitCode {
    let snap = snapshot::collect(Path::new("."));
    if !snap.has_commit {
        println!("laws: SKIP (pre-init)");
        return ExitCode::from(2);
    }
    println!("declared tests: {}", laws::count_tests_in(&snap.sources));
    for law in laws::LAWS {
        let status = laws::effective_status(law, &snap);
        println!(
            "{} | owner {} | effective {} | red cases {}",
            law.name,
            law.owner_row,
            status,
            law.reds.len()
        );
        if status == "OK" {
            for finding in (law.check)(&snap) {
                println!("  - {finding}");
            }
        }
    }
    for error in &snap.gather_errors {
        eprintln!("gather: {error}");
    }
    if snap.gather_errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn usage() {
    eprintln!("usage: cargo run -p xtask -- <verify|laws>");
}

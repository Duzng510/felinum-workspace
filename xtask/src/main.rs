//! Repository gate: `verify` prints the verdict contract, `laws` reports each law's state,
//! `ts-types` regenerates the wire mirror `desktop/` imports, `theme-pin` regenerates the palette pin.

mod gate;
mod handoff;
mod laws;
mod licences;
mod msrv;
mod palette;
mod platform;
mod registry;
mod secrets;
mod sha256;
mod snapshot;
mod tstypes;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("verify") => gate::run_and_report(),
        Some("laws") => report_laws(),
        Some("ts-types") => tstypes::command(args.iter().skip(2).any(|arg| arg == "--check")),
        Some("theme-pin") => palette::command(args.iter().skip(2).any(|arg| arg == "--write")),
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
        report_unit(law.name, law.owner_row, law.check, law.reds, &snap);
    }
    for scan in secrets::SCANS {
        report_unit(scan.name, scan.owner_row, scan.check, scan.reds, &snap);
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

fn report_unit(
    name: &str,
    owner_row: &str,
    run: laws::Check,
    reds: &'static [laws::RedCase],
    snap: &snapshot::Snapshot,
) {
    let status = laws::row_status(owner_row, snap);
    println!(
        "{name} | owner {owner_row} | effective {status} | red cases {}",
        reds.len()
    );
    if status == "OK" {
        for finding in run(snap) {
            println!("  - {finding}");
        }
    }
}

fn usage() {
    eprintln!("usage: cargo run -p xtask -- <verify|laws|ts-types [--check]|theme-pin [--write]>");
}

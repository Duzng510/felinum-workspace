use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("verify") => {
            eprintln!("verify: not implemented yet (laws and verdict contract land in T002)");
        }
        Some("laws") => {
            eprintln!("laws: not implemented yet (lands in T002)");
        }
        _ => {
            eprintln!("usage: cargo run -p xtask -- <verify|laws>");
        }
    }
    ExitCode::FAILURE
}

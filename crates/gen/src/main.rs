//! Generates the daily puzzles ahead of time and emits SQL for D1
//! (docs/design.md, section 5.2).
//!
//! This runs in GitHub Actions on a public repository: never print puzzles,
//! seeds or solutions.

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!("daily-gen: not implemented yet");
    ExitCode::FAILURE
}

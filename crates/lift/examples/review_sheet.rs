//! Writes the lift engineer's review sheet: `cargo run -p cadcraft-lift --example review_sheet --
//! <out.html>` (default `review-sheet.html`). One self-contained HTML document, A3 landscape, a page
//! per crane type; see `tests/it/review.rs`.

#[path = "../tests/it/poses.rs"]
mod poses;
#[path = "../tests/it/review.rs"]
mod review;
#[path = "../tests/it/svg.rs"]
mod svg;

use std::process::{Command, ExitCode};

/// One line of `git` output, or a stand-in when git cannot say.
fn git(args: &[&str]) -> String {
    Command::new("git")
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "(not recorded)".to_string())
}

fn main() -> ExitCode {
    let out = std::env::args().nth(1).unwrap_or_else(|| "review-sheet.html".to_string());
    let html = review::sheet_for(&git(&["rev-parse", "--short", "HEAD"]), &git(&["log", "-1", "--format=%cs"]));
    match std::fs::write(&out, html) {
        Ok(()) => {
            println!("wrote {out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("could not write {out}: {e}");
            ExitCode::FAILURE
        }
    }
}

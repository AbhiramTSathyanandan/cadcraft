//! The launcher a coding agent starts (stdio MCP) to work in the signed-in Craneye CAD app on this
//! computer. It holds no drawing session, no account code and no keychain: it finds the app through
//! the discovery file of its own stage, talks to `127.0.0.1:<port>` with the app's token, and the
//! app does the rest (confines folders, asks before saving, refuses what an agent may not do).

mod discovery;

use std::io::Write;

pub use discovery::{Launcher, Refusal, STAGE};

/// What the launcher was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    /// Serve MCP on stdin and stdout.
    Serve,
    Version,
    Help,
    /// Print the connection state for a person and exit.
    Status,
}

/// The only arguments there are: none (serve), `--version`, `--help` and `--status`. There is no
/// headless mode and no file roots here: the app confines the agent.
pub fn parse_args(args: &[String]) -> Result<Mode, String> {
    match args {
        [] => Ok(Mode::Serve),
        [one] if one == "--version" || one == "-V" => Ok(Mode::Version),
        [one] if one == "--help" || one == "-h" => Ok(Mode::Help),
        [one] if one == "--status" => Ok(Mode::Status),
        [other, ..] => Err(format!("unknown argument {other:?}; try --help")),
    }
}

const HELP: &str = "craneye-cad-mcp: connects a coding agent (over MCP, on stdin and stdout) to Craneye CAD.\n\
\n\
Usage: craneye-cad-mcp [--version | --help | --status]\n\
\n\
Open Craneye CAD, sign in, and switch on \"Connect a coding agent\"; then add this program to your\n\
coding agent as an MCP server (the panel shows the exact line). It works only with the app of its\n\
own stage and only while you are signed in.\n\
\n\
  --status   say whether Craneye CAD can be reached, and if not why\n\
  --version  print the version\n\
  --help     print this text\n";

/// Run with `args`; the exit code.
pub fn run(args: &[String]) -> i32 {
    let mode = match parse_args(args) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("craneye-cad-mcp: {e}");
            return 2;
        }
    };
    match mode {
        Mode::Version => {
            println!("craneye-cad-mcp {} ({STAGE})", env!("CARGO_PKG_VERSION"));
            0
        }
        Mode::Help => {
            print!("{HELP}");
            0
        }
        Mode::Status => {
            let (ok, text) = Launcher::new(STAGE).status();
            println!("{text}");
            i32::from(!ok)
        }
        Mode::Serve => {
            let stdin = std::io::stdin();
            let stdout = std::io::stdout();
            let server = cadcraft_mcp::Server::with_profile(Box::new(Launcher::new(STAGE)), cadcraft_mcp::Profile::craneye());
            let mut server = server;
            match server.serve(stdin.lock(), stdout.lock()) {
                Ok(()) => 0,
                Err(e) => {
                    let _ = writeln!(std::io::stderr(), "craneye-cad-mcp: {e}");
                    1
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn launcher_has_no_headless_mode() {
        assert_eq!(parse_args(&a(&[])), Ok(Mode::Serve));
        assert_eq!(parse_args(&a(&["--version"])), Ok(Mode::Version));
        assert_eq!(parse_args(&a(&["--help"])), Ok(Mode::Help));
        assert_eq!(parse_args(&a(&["--status"])), Ok(Mode::Status));
        for bad in [
            &["mcp"][..],
            &["--headless"],
            &["--connect", "127.0.0.1:1"],
            &["--control", "5"],
            &["--automation-read-root", "/"],
            &["--automation-write-root", "/"],
            &["--launch"],
            &["--status", "--headless"],
            &["--version", "x"],
            &[""],
        ] {
            assert!(parse_args(&a(bad)).is_err(), "{bad:?}");
        }
    }
}

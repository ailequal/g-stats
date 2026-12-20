//! `g-stats-daemon`: samples system statistics and streams them as JSON lines.
//!
//! It is normally started by the GNOME Shell extension, which reads its stdout and writes
//! commands to its stdin (see `docs/protocol.md`). It can also be run by hand to inspect
//! the data stream: `g-stats-daemon --pretty`.

mod cli;
mod config;
mod daemon;
mod io;
mod sampler;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args = match cli::Args::parse() {
        Ok(cli::Command::Run(args)) => args,
        Ok(cli::Command::Exit(message)) => {
            print!("{message}");
            return ExitCode::SUCCESS;
        }
        Err(err) => {
            eprintln!("g-stats-daemon: {err}\nTry --help.");
            return ExitCode::from(2);
        }
    };

    match daemon::run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("g-stats-daemon: {err}");
            ExitCode::FAILURE
        }
    }
}

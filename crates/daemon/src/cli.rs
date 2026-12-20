use std::path::PathBuf;

use g_stats_protocol::DEFAULT_CONFIG_TOML;

const HELP: &str = "\
g-stats-daemon - system statistics sampler for the g-stats GNOME Shell extension

Streams one JSON object per line on stdout and accepts commands on stdin.
Exits when stdin is closed or the parent process dies.

USAGE:
    g-stats-daemon [OPTIONS]

OPTIONS:
    -c, --config <PATH>       Configuration file
                              [default: $XDG_CONFIG_HOME/g-stats/config.toml]
        --once                Print the first complete sample and exit
        --pretty              Pretty-print JSON (for humans; the extension needs one line per message)
        --print-default-config
                              Print the documented default configuration and exit
    -V, --version             Print version and exit
    -h, --help                Print this help and exit
";

#[derive(Debug, Clone, Default)]
pub struct Args {
    pub config: Option<PathBuf>,
    pub once: bool,
    pub pretty: bool,
}

#[derive(Debug)]
pub enum Command {
    Run(Args),
    /// Print the message and exit successfully.
    Exit(String),
}

impl Args {
    pub fn parse() -> Result<Command, lexopt::Error> {
        use lexopt::prelude::*;

        let mut args = Self::default();
        let mut parser = lexopt::Parser::from_env();
        while let Some(arg) = parser.next()? {
            match arg {
                Short('c') | Long("config") => args.config = Some(parser.value()?.into()),
                Long("once") => args.once = true,
                Long("pretty") => args.pretty = true,
                Long("print-default-config") => {
                    return Ok(Command::Exit(DEFAULT_CONFIG_TOML.to_owned()));
                }
                Short('V') | Long("version") => {
                    return Ok(Command::Exit(format!(
                        "g-stats-daemon {}\n",
                        env!("CARGO_PKG_VERSION")
                    )));
                }
                Short('h') | Long("help") => return Ok(Command::Exit(HELP.to_owned())),
                _ => return Err(arg.unexpected()),
            }
        }
        Ok(Command::Run(args))
    }
}

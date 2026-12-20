//! The main loop: one thread, no async runtime.
//!
//! Each iteration waits on stdin with `poll()` until the next tick is due, so commands are
//! handled immediately and the process sleeps the rest of the time.

use std::io;
use std::time::{Duration, Instant};

use g_stats_core::Root;
use g_stats_protocol::{ClientMessage, Config, DaemonMessage, PROTOCOL_VERSION};

use crate::cli::Args;
use crate::config::{self, ConfigWatcher, Loaded};
use crate::io::{Commands, Input, Output};
use crate::sampler::Sampler;

pub fn run(args: &Args) -> io::Result<()> {
    // If the extension (our parent) dies without closing our stdin, the kernel sends us
    // SIGTERM instead of leaving an orphan behind.
    if !args.once {
        rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::TERM))?;
    }

    let mut out = Output::new(args.pretty);
    let mut commands = Commands::new(!args.once);
    let mut watcher = ConfigWatcher::new(args.config.clone().or_else(config::default_path));

    out.send(&DaemonMessage::Hello {
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    })?;
    let mut config = Config::default();
    let initial = watcher.load_initial();
    if matches!(initial, Loaded::Error(_)) {
        // A broken file at start-up: run on the defaults, and say so. The defaults go first
        // because the extension clears its error line on every `config` message.
        out.send(&DaemonMessage::Config {
            config: config.clone(),
            warnings: Vec::new(),
        })?;
    }
    apply(initial, &mut config, &mut out)?;
    // Off until the extension says otherwise (it does right after every start).
    let mut power_saver = false;
    let mut announced = None;
    announce_interval(&config, power_saver, &mut announced, &mut out)?;

    let root = Root::default();
    let mut sampler = Sampler::new(&root, &config);
    let mut received = Vec::new();
    let mut next_tick = Instant::now();
    let mut last_tick = None;

    loop {
        let now = Instant::now();
        if now >= next_tick {
            if let Some(loaded) = watcher.poll() {
                if apply(loaded, &mut config, &mut out)? {
                    sampler.configure(&config);
                    announce_interval(&config, power_saver, &mut announced, &mut out)?;
                }
            }

            let sample = sampler.sample();
            // Rates need two readings, so the second tick is the first complete one. (Not
            // "has CPU data": with no CPU widget the CPU is never read, and `--once` would
            // wait forever.)
            let complete = sample.seq >= 1;
            out.send(&DaemonMessage::Sample(sample))?;
            if args.once && complete {
                return Ok(());
            }

            last_tick = Some(now);
            let interval = Duration::from_millis(config.interval_for(power_saver).into());
            next_tick += interval;
            // Fell behind (stalled, or the interval just shrank): restart the schedule
            // from now instead of bursting to catch up.
            if next_tick <= now {
                next_tick = now + interval;
            }
            continue;
        }

        match commands.wait(next_tick - now, &mut received)? {
            Input::Closed => return Ok(()),
            Input::Timeout => {}
        }
        for msg in received.drain(..) {
            match msg {
                ClientMessage::SetDetail { enabled } => {
                    if enabled != sampler.detail() {
                        sampler.set_detail(enabled);
                        // Respond right away instead of up to one interval later.
                        next_tick = Instant::now();
                    }
                }
                ClientMessage::SetPowerSaver { enabled } => {
                    if enabled != power_saver {
                        power_saver = enabled;
                        if announce_interval(&config, power_saver, &mut announced, &mut out)? {
                            // Count the new interval from the last tick: leaving power saver
                            // refreshes sooner instead of finishing the long wait first.
                            let interval =
                                Duration::from_millis(config.interval_for(power_saver).into());
                            let now = Instant::now();
                            next_tick = last_tick.map_or(now, |t| t + interval).max(now);
                        }
                    }
                }
                ClientMessage::EnsureConfigFile => {
                    let reply = match watcher.path() {
                        Some(path) => match config::ensure_file(path) {
                            Ok(()) => DaemonMessage::ConfigFile {
                                path: path.display().to_string(),
                            },
                            Err(err) => DaemonMessage::Error {
                                message: format!("Could not create {}: {err}", path.display()),
                            },
                        },
                        None => DaemonMessage::Error {
                            message:
                                "No configuration path: neither XDG_CONFIG_HOME nor HOME is set"
                                    .to_owned(),
                        },
                    };
                    out.send(&reply)?;
                }
            }
        }
    }
}

/// Sends an `interval` message if the refresh interval in effect (or whether it comes from
/// power saver) changed since the last one. Returns whether it was sent.
fn announce_interval(
    config: &Config,
    power_saver: bool,
    announced: &mut Option<(u32, bool)>,
    out: &mut Output,
) -> io::Result<bool> {
    let interval_ms = config.interval_for(power_saver);
    let saving = interval_ms != config.interval_ms;
    if *announced == Some((interval_ms, saving)) {
        return Ok(false);
    }
    // Logged on changes only (not for the normal interval at start-up), so `just logs`
    // shows when power saver takes effect.
    if announced.is_some() || saving {
        let reason = if saving { " (power saver)" } else { "" };
        eprintln!("g-stats-daemon: refreshing every {interval_ms} ms{reason}");
    }
    *announced = Some((interval_ms, saving));
    out.send(&DaemonMessage::Interval {
        interval_ms,
        power_saver: saving,
    })?;
    Ok(true)
}

/// Applies a (re)loaded configuration and tells the extension. Returns whether the
/// effective configuration changed.
fn apply(loaded: Loaded, config: &mut Config, out: &mut Output) -> io::Result<bool> {
    match loaded {
        Loaded::Config(new, warnings) => {
            for warning in &warnings {
                eprintln!("g-stats-daemon: config: {warning}");
            }
            *config = new;
            out.send(&DaemonMessage::Config {
                config: config.clone(),
                warnings,
            })?;
            Ok(true)
        }
        Loaded::Error(message) => {
            eprintln!("g-stats-daemon: config: {message}");
            out.send(&DaemonMessage::Error {
                message: format!("Configuration not applied: {message}"),
            })?;
            Ok(false)
        }
    }
}

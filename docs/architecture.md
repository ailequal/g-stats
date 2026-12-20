# Architecture

## Overview

```
┌──────────────── gnome-shell ────────────────┐                  ┌──────── g-stats-daemon (Rust) ────────┐
│ g-stats extension (TypeScript → GJS)        │  stdin: commands │ readers for /proc and /sys             │
│ • spawns and supervises the daemon          │ ───────────────▶ │ config.toml loading and hot reload     │
│ • top bar widgets, dropdown, charts         │ ◀─────────────── │ one thread, no async runtime           │
│ • no file I/O, no parsing of /proc          │  stdout: JSON    │ idles in poll() between ticks          │
└─────────────────────────────────────────────┘  one line/tick   └────────────────────────────────────────┘
```

GNOME Shell extensions must be JavaScript and run inside the compositor's main thread. Every
millisecond spent there is a millisecond the desktop is not drawing frames. g-stats keeps
that thread's work small: it parses one short JSON line per tick and updates a few widgets.
Reading and parsing kernel files, computing rates and scanning processes all happen in the
daemon ([why](decisions.md#a-rust-daemon-and-a-thin-typescript-extension)).

## Components

### `crates/protocol`: wire types and config schema

- Rust types for every message ([protocol.md](protocol.md)) and for `config.toml`
  ([configuration.md](configuration.md)).
- The TypeScript types in `extension/src/generated/` are generated from these types with
  `ts-rs` (`just gen-types`). The two sides cannot drift: `just check` fails if the generated
  files are out of date.
- Embeds `config/default.toml`. A test checks that the file parses to `Config::default()`.

### `crates/core`: readers

- Pure parsing functions over `&str`, tested against real snapshots in `tests/fixtures/`.
- Stateful samplers that keep the previous counters to compute rates. They reuse their
  buffers between ticks and read through a `Root`, so tests can point them at a fixture tree.
- Never panics on unexpected kernel output: malformed lines are skipped, and missing files
  produce `null` values.

### `crates/daemon`: the `g-stats-daemon` binary

- `daemon.rs`: the main loop. It waits on stdin with `poll()` until the next tick, then
  samples, writes one line, and goes back to sleep.
- `sampler.rs`: owns all readers and assembles each `Sample` according to the config and to
  whether detail mode is on.
- `config.rs`: finds and loads `config.toml` and watches it with one `stat()` per tick.
- `io.rs`: buffered JSON output and the non-blocking reader for stdin commands.
- `cli.rs`: options for running by hand (`--pretty`, `--once`, `--print-default-config`).

### `extension/`: the GNOME Shell extension

- `src/extension.ts`: `enable()` and `disable()`. Creates the daemon client and places the
  indicator once the first config message arrives.
- `src/daemon/client.ts`: spawns the daemon with `Gio.Subprocess`, reads lines
  asynchronously, queues writes, and restarts the daemon with backoff. Each line is handled
  through a guard (`util/guard.ts`): an exception is logged, at most once a minute, and the
  next line is still read, so a bug in one update cannot freeze the top bar.
- `src/power-profile.ts`: follows GNOME's power mode through power-profiles-daemon's D-Bus
  interface on the system bus (`org.freedesktop.UPower.PowerProfiles`, `ActiveProfile`),
  asynchronously, as GNOME Shell's own Power Mode menu does. The extension forwards
  "Power Saver" on/off to the daemon with `set_power_saver`. The power mode and the battery
  are the only inputs the extension reads itself: D-Bus is built into GJS, while reading
  them in the daemon would add a D-Bus library and a second event source to a loop that
  otherwise only waits on stdin
  ([why](decisions.md#power-mode-and-battery-from-gnomes-services)).
- `src/battery-watcher.ts`: follows the battery through UPower on the system bus (the
  combined DisplayDevice for state, watts and time left; each system battery for health and
  cycles), push-based like the power mode. Reading the battery from sysfs in the daemon
  would cost ~2.5 ms of CPU per reading on the reference ThinkPad; UPower already polls it
  for GNOME's own icon ([data-sources.md](data-sources.md#battery)). Battery data
  goes straight from the watcher to the indicator, not through the daemon.
- `src/ui/`: the top bar button (`indicator.ts`), its widgets (`widgets/`) and the dropdown
  (`dropdown/`), as specified in [ui.md](ui.md). Pure layout math (`geometry.ts`), the CPU
  bar smoothing (`smoothing.ts`) and the chart history (`history.ts`) are unit-tested under
  Node.
- `src/util/`: pure helpers (formatting, battery figures, GType names, the guard
  that keeps one failing message from stopping the client) that are unit-tested under Node.
- `src/dev-loader.ts`: not part of the extension itself. `just install` installs it as
  `extension.js` in front of the real build, so `just reload` can load new code without a
  re-login ([development.md](development.md#the-reloadable-layout)).
- `icons/`: bundled symbolic icons (CPU, memory, network arrows, the fallback chart icon).
- `src/generated/`: protocol types generated from Rust. Do not edit them by hand.

## Lifecycle

| Event | What happens |
| --- | --- |
| Extension enabled (login, unlock) | Daemon spawned → `hello` → `config` → `interval` → `sample` every interval. The extension answers `hello` with the current power mode. The indicator is added when the first `config` arrives. |
| Dropdown opened / closed | `set_detail` sent. The daemon starts or stops the expensive readers and ticks once immediately. |
| Power mode enters or leaves "Power Saver" | The extension sends `set_power_saver`. The daemon switches to `power_saver_interval_ms` (2 s by default) or back, and confirms with an `interval` message. Without power-profiles-daemon the mode counts as not power saver. |
| UPower reports a battery change (about every 30 s on battery, and on plug or unplug) | The battery widget and the dropdown's Battery section update. The state change is logged (`[g-stats] battery: charging (+25.0 W)`). |
| `config.toml` saved | Within about two ticks the daemon sends a new `config`. The extension moves or rebuilds what changed. A broken file is not applied: the daemon sends an `error` instead, and the dropdown shows it. |
| Broken `config.toml` at start-up | The daemon sends the default `config`, then the `error`, so g-stats appears with the defaults and explains why. |
| Button moved by a config change | The indicator is rebuilt in the new place. The extension resets detail mode, since the old dropdown may have been open. |
| Daemon crashes | The client restarts it after 1, 2, 5, 10, then 30 s, and resends the power mode (and detail mode, if the dropdown is open) after its `hello`. After more than 5 crashes in 2 minutes it gives up and shows ⚠ with the reason in the dropdown. |
| Extension disabled (logout, lock screen) | stdin is closed and SIGTERM is sent. The daemon exits on stdin EOF. |
| gnome-shell crashes | The kernel delivers SIGTERM to the daemon (`PR_SET_PDEATHSIG`), so it never lingers. |

The extension declares no `unlock-dialog` session mode, so GNOME disables it on the lock
screen and nothing is sampled while the screen is locked.

## Repository layout

```
g-stats/
├── README.md                 # what it is, the supported setup, install and uninstall
├── .github/
│   ├── workflows/            # CI (checks, headless GNOME Shell tests) and Release
│   └── dependabot.yml        # weekly updates of the pinned actions and dependencies
├── CHANGELOG.md              # Keep a Changelog
├── LICENSE                   # MIT
├── justfile                  # every task: build, check, install, smoke/nested shells, logs
├── Cargo.toml                # Rust workspace, shared lints and release profile, the version
├── .nvmrc                    # Node.js version for nvm: the current LTS (lts/*)
├── config/
│   ├── default.toml          # documented reference config (embedded in the daemon)
│   ├── examples/             # ready-made configs, validated by a unit test
│   └── tests/                # edge-case configs with checked expectations
├── crates/
│   ├── protocol/             # wire types and config schema (source of the TS types)
│   ├── core/                 # readers: cpu, memory, network, sensors, processes, system
│   │   └── tests/fixtures/   # real /proc and /sys snapshots, one folder per machine
│   └── daemon/               # the g-stats-daemon binary: loop, config watcher, stdio
│       └── tests/            # end-to-end tests of the binary, version check
├── extension/
│   ├── metadata.json         # UUID, supported shell version
│   ├── stylesheet.css
│   ├── icons/                # bundled symbolic icons
│   ├── package.json          # pinned TypeScript, oxlint, oxfmt, GNOME type definitions
│   └── src/
│       ├── extension.ts      # enable()/disable(), placement, actions
│       ├── power-profile.ts  # follows GNOME's power mode (D-Bus)
│       ├── battery-watcher.ts  # follows the battery through UPower (D-Bus)
│       ├── daemon/           # child process supervision and the line protocol
│       ├── ui/               # indicator, widgets/, dropdown/, pure geometry, smoothing, history
│       ├── util/             # pure helpers: formatting, battery, GType names, guard
│       ├── dev-loader.ts     # installed by `just install` in front of the real build
│       └── generated/        # protocol types generated from Rust (do not edit)
├── scripts/                  # install, tests, screenshots, measurements, fixtures; the Python
│                             #   helpers' uv project (pyproject.toml, uv.lock)
├── docs/                     # this documentation, and the README picture (screenshot.png)
├── build/                    # (ignored) staged extension, g-stats.zip and SHA256SUMS
└── .dev/                     # (ignored) sandboxes of the test shells
```

The extension directory (as packaged by `just package`) looks like this:

```
g-stats@ailequal.github.io/
├── extension.js, power-profile.js, battery-watcher.js, daemon/, ui/, util/   # compiled TypeScript
├── metadata.json, stylesheet.css, LICENSE, icons/
└── bin/g-stats-daemon                    # the daemon ships inside the extension
```

`just install` puts that directory in `builds/<id>/` behind a small loader, so `just reload`
can load new code without a re-login ([development.md](development.md#the-reloadable-layout)).

The daemon ships inside the extension directory, so the extension and daemon versions always
match. A bundled binary means the extension cannot be published on extensions.gnome.org,
which forbids binaries; the project is distributed from GitHub instead
([why](decisions.md#distributed-from-github-under-mit)).

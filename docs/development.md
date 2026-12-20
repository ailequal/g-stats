# Development

How to build, run, test and release g-stats. For how it is designed, see
[architecture.md](architecture.md) and [decisions.md](decisions.md).

## Toolchain

| Tool | Version | Used for |
| --- | --- | --- |
| Rust | 1.85+ from [rustup](https://rustup.rs) (edition 2024; the tests pass on 1.85, 1.93 and the current stable: `rustup toolchain install 1.85`, then `cargo +1.85 test`, checks the minimum) | The daemon and its readers |
| Node.js | the current LTS release, from [nvm](https://github.com/nvm-sh/nvm): `.nvmrc` says `lts/*`, so `nvm install` in the repository picks it; 26 or newer is required (`engines` in `extension/package.json`, checked by `just preflight`) | Running the TypeScript toolchain and the TS unit tests (TypeScript files run directly, thanks to Node's type stripping) |
| TypeScript | 7.0.2 (pinned) | Type checking and compiling the extension to plain ES modules |
| oxlint / oxfmt | 1.98.0 / 0.83.0 (pinned) | Linting and formatting TypeScript (see [Conventions](#conventions)) |
| `@girs/gnome-shell` / `@girs/gjs` | 50.0.4 / 4.9.0 (pinned) | Type definitions for GNOME Shell 50 and GJS |
| just | any recent | Task runner (`justfile`) |
| `mutter-dev-bin` | distro package (`sudo apt install mutter-dev-bin`) | Provides `mutter-devkit`, the window `just nested` draws into |
| [uv](https://docs.astral.sh/uv/) | any recent (tested with 0.13) | Runs the Python helpers of the headless tests and of fixture capture, in a pinned environment ([Python helpers](#python-helpers)) |
| `zip` | distro package (`sudo apt install zip`) | `just package` |

Installing the build tools is described in [installation.md](installation.md#1-install-the-build-tools).
The TypeScript tools are project-local dev dependencies (`extension/package.json`, exact
versions plus a lockfile), and so is the Python helpers' one (`scripts/pyproject.toml`,
`scripts/uv.lock`). Nothing is installed globally. Run `nvm install` and then `just setup`
once after cloning. uv comes from its official installer, into `~/.local/bin`
(`curl -LsSf https://astral.sh/uv/install.sh | sh`; other ways are in
[its documentation](https://docs.astral.sh/uv/getting-started/installation/)); the first
test that needs Python prepares the rest by itself.

## Everyday commands

```sh
just                # list recipes
just check          # fmt-check + lint + generated-types check + all tests
just fmt            # format Rust and TypeScript
just run-daemon     # watch the live JSON stream in the terminal
just nested         # try the extension in a throwaway GNOME Shell window
just smoke          # headless check: extension ACTIVE, daemon running, clean shutdown
just smoke .dev/panel.png   # … plus screenshots of the top bar, the dropdown and a hot reload
just smoke-configs  # smoke test + screenshots once per config in config/tests/ (or: examples, all)
just measure        # CPU time g-stats adds to gnome-shell (takes a few minutes)
just readme-screenshot  # the README picture, docs/screenshot.png (about a minute)
just reload-test    # headless check that `just reload` swaps in a new build
just power-saver-test  # headless check of the automatic power saver interval
just battery-test   # headless check of the battery widget and section (fake UPower)
just preflight      # can this machine build and run g-stats? (part of `just install`)
just install        # check, build, install and turn on (first time: log out once)
just reload         # reinstall + disable/enable: applies every change, no re-login
just uninstall      # remove the extension, keep ~/.config/g-stats (`just purge`: both)
just install-test   # headless check of install, update, uninstall and purge in a sandbox
just package        # the release zip, build/g-stats.zip, and build/SHA256SUMS
just package-test   # check the zip and install it as users do, in a headless sandbox
just set-version 1.1.0   # write a new version into every file that carries it
just release-notes  # preview the release notes of the current version
just logs           # follow gnome-shell's journal, filtered to g-stats
```

## Working on the daemon

The daemon runs fine without GNOME, so most work never needs a shell:

```sh
just run-daemon                      # pretty JSON, one object per tick
just run-daemon --config my.toml     # try a config file
just sample                          # one complete sample, then exit
```

Type `{"type":"set_detail","enabled":true}` and press Enter to switch detail mode on;
Ctrl+D closes stdin and the daemon exits, as it does when the extension disables it.

When changing anything in `crates/protocol`, run `just gen-types` and commit the regenerated
`extension/src/generated/` files. `just check` fails if they are stale.

## Working on the extension

On Wayland, GNOME Shell cannot be restarted in place. There are three ways to run the
extension: a nested shell in a window, a headless shell for automated checks
([Testing](#testing)), and your real session through `just reload`.

### Nested shell (recommended while iterating)

```sh
just nested
```

This builds everything, copies the extension into a sandbox in `.dev/`, and starts
`gnome-shell --devkit --wayland --mode=ubuntu` in a window. Details:

- The sandbox has its own `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and dconf database, so enabling
  the extension there does not change your real session. The headless tests use the same
  kind of sandbox.
- Ubuntu's own shell extensions are disabled in the sandbox. Some of them reach outside it:
  without this, the sandboxed desktop-icons extension makes the real session restart its
  desktop icons process every time a test shell starts.
- The g-stats config for the nested shell is `.dev/config/g-stats/config.toml`.
- Close the window to end the session; run `just nested` again after changes.
- Logs go to the terminal that started it.
- `mutter-devkit` (from `mutter-dev-bin`) provides the window the nested compositor draws
  into. GNOME's own guide warns that the nested shell is not a security sandbox: it runs as
  your user, with access to your files.

### Real session

```sh
just install    # build, install and turn on (it is pre-enabled on a first install)
# first install only: log out and back in; g-stats starts by itself
# after that, for any change:
just reload     # or `just install`, which also restarts a running g-stats
```

What needs a new login, as checked against GNOME Shell 50's `ui/extensionSystem.js` and
`ui/extensionDownloader.js`:

| Change | How to apply it |
| --- | --- |
| First install | **Log out and back in once.** The shell only discovers extension directories when it starts. Installs from extensions.gnome.org skip this because the shell downloads and loads them itself; that path only exists for extensions hosted there. Copying files and `gnome-extensions install` both wait for the next start. |
| TypeScript, daemon, stylesheet, icons, switching branches | `just reload`, thanks to the reloadable layout below. |
| `config.toml` (including `panel.style`) | Nothing: applied about 2 s after saving. |

`just install` copies the new build and, if g-stats is running, restarts it like
`just reload`. On a first install, when the shell does not know the extension yet, it adds
it to the `enabled-extensions` setting instead (`scripts/enable-extension.sh`), since
`gnome-extensions enable` refuses an extension the shell has not discovered.

#### The reloadable layout

GNOME Shell imports an extension's `extension.js` once per session and caches ES modules by
URL ("Extensions can only be imported once" in `extensionSystem.js`), so disable/enable
normally keeps running the old code. `just install` therefore does not install the
extension's own `extension.js` at the top ([why](decisions.md#a-reloadable-install)). It
installs:

```
g-stats@ailequal.github.io/
├── extension.js            # the development loader (extension/src/dev-loader.ts)
├── metadata.json, stylesheet.css
├── bin, icons              # links to the newest build's folders (see "Costs" below)
└── builds/
    ├── 20261218-091224-440001/   # a complete build: compiled TypeScript, icons, bin/
    └── current                   # id of the newest build
```

On every enable the loader reads `builds/current` and imports that build's `extension.js`. A
new folder is a new URL, so the module cache cannot return old code. The build runs with
its own folder as the extension's path, so it starts its own daemon and uses its own icons.
The shell loads `stylesheet.css` from the top on every enable.

Two details make this work:

- **GType names.** GObject class names can be registered only once per process, and the
  previous build's classes stay registered. In a reloadable install each class name carries
  the build id (`GStatsIndicator_20261218-091224-440001`, see `extension/src/util/gtype.ts`).
  A normal install keeps the plain names.
- **Cleanup.** Each install keeps the previous build (the shell may still be running it) and
  deletes older ones (`scripts/install-extension.sh`).

Costs: replacing a standard-layout install (made by hand or from a zip) needs one more
log-out, since the running shell still has that install's `extension.js`. Until then, that
code looks for `bin/g-stats-daemon` and `icons/` at the top of the directory; the `bin` and
`icons` links keep it working after a `just reload` (with the new daemon, but the earlier
interface). Each reload leaves the previous build's modules in the shell's memory (a few
hundred kB) until the next login. The install by hand and `just package` use the standard
layout without the loader, and so do the smoke tests. `just reload-test` checks the whole
cycle in a headless shell, starting from the standard layout: a reload before the re-login
(the old code must keep working), the re-login (the loader must start the newest build),
then reloads (the new build's modules and daemon must be the ones running) and the cleanup
of old builds.

### Logs

`just logs` shows `[g-stats]` messages from the extension and `g-stats-daemon:` messages from
the daemon, since the daemon's stderr is inherited by gnome-shell. Only changes and problems
are logged (a new build taking over, a power mode or battery state change, warnings,
errors), so a normal session, where every unlock enables the extension again, leaves nothing
in the journal. Routine lines (`enabled: <url>`, `daemon <version> started`, the first
battery reading, the same build again) are debug messages. The headless tests show them by
setting `G_MESSAGES_DEBUG="GNOME Shell"`, and so does
`G_MESSAGES_DEBUG="GNOME Shell" just nested`.

## Testing

| Layer | What | How | Run |
| --- | --- | --- | --- |
| Parsers | Every `/proc` and `/sys` format, plus sensor discovery on made-up trees (AMD CPUs, a desktop board with empty fan headers, SATA SSDs and hard disks, rediscovery) | Pure functions tested against real snapshots and hand-written edge cases (old kernels, offline CPUs, counters going backwards, garbage) | `just test-rust` |
| Samplers | Rates, grouping, state across ticks, the fixed process-table size | Samplers read through a `Root` pointed at a fixture tree | `just test-rust` |
| Daemon | Config loading, reload debounce and error messages, stdin command parsing, sampling cadence | Unit tests with temporary files and in-memory buffers | `just test-rust` |
| Daemon binary | Command-line options, first protocol messages, start-up with a broken config, exit on stdin EOF | Integration tests running the real binary (`crates/daemon/tests/cli.rs`) | `just test-rust` |
| Versions | The daemon, the extension and the Python helpers carry the same version | `crates/daemon/tests/versions.rs` | `just test-rust` |
| Protocol | Wire format stability | Serialization tests, plus the generated TS types checked by `just check-types` | `just check` |
| Extension logic | Formatting (including the battery rows), a failing daemon message not stopping the client's read loop, chart geometry (bar widths, pixel snapping, repaint keys), network marker activity, CPU bar smoothing (rise/fall rates, interval independence, pixel hysteresis), chart history and scale | Node's built-in test runner on `*.test.ts` files next to the pure modules (no GNOME needed) | `just test-ts` |
| Extension smoke | Loads in GNOME Shell 50, spawns the daemon, stops it on disable, no JS errors; with a screenshot path also the dropdown and config hot reload | Headless isolated shell (`scripts/smoke-test.sh`), screenshots | `just smoke .dev/panel.png` |
| Install and uninstall | `just install` pre-enables a first install so g-stats starts at the next log-in by itself; a reinstall while running switches to the new build at once; a disabled extension is enabled again; `just uninstall` removes files, daemon and settings and keeps the configuration; `just purge` deletes the configuration too; both are harmless with nothing installed. Then the install and removal without `just`, with the commands of installation.md. The real recipes and commands run, but in a sandbox (private bus, settings and folders) | Headless isolated shell (`scripts/install-test.sh`); `just preflight` on the machine itself | `just install-test` |
| Reload without re-login | Switch from the standard layout of a zip install (its code keeps working until the re-login), then a new build takes over on each disable/enable: its own modules run, one daemon from its folder, old builds cleaned up | Headless isolated shell (`scripts/reload-test.sh`) | `just reload-test` |
| Battery | Every state: discharging, charging, plugged in but not charging, a second battery added and removed, UPower stopping and coming back, no battery at all; mouse batteries ignored. Logged state changes are checked; screenshots per step for the widget and the dropdown section | Unit tests for the figures and texts (`util/battery.test.ts`); headless isolated shell with a fake UPower on the private bus (`scripts/battery-test.sh`, `scripts/fake-upower.py`) | `just test-ts`; `just battery-test` |
| Power saver | The power mode drives the refresh interval: 1 s in balanced, 2 s in power saver, kept across a daemon restart, back to 1 s when the mode changes or the service disappears. Tick counts are measured, not inferred from logs. | Headless isolated shell with a fake power-profiles-daemon on the private bus (`scripts/power-saver-test.sh`, `scripts/fake-power-profiles.py`); the end-to-end timing test of the binary (`crates/daemon/tests/cli.rs`) | `just power-saver-test`; `just test-rust` |
| Configurations | Every example and edge-case config file parses to what it should; the examples together change every option and use every value of each choice; each file renders in GNOME Shell | Unit tests over `config/examples/` and `config/tests/`; `scripts/smoke-configs.sh` runs the smoke test once per file with screenshots | `just test-rust`; `just smoke-configs [tests\|examples\|all]` |
| Release zip | Checksum, contents and version, then installed the way users install a release: `gnome-extensions install`, a log-in, `gnome-extensions enable`, an update over the running one, `gnome-extensions uninstall` | Headless isolated shell (`scripts/package-test.sh`); the Release workflow runs it on the very zip it publishes | `just package-test` |
| Shell cost | CPU time g-stats adds to gnome-shell | Headless shells with and without the extension, medians of several runs (`scripts/measure-shell-cost.sh`) | `just measure` |
| Extension UI | Rendering, interaction, lifecycle, leaks | The [release checklist](#release-checklist), in `just nested` and then in the real session | — |

The headless tests run GNOME Shell itself (from Ubuntu) in a sandbox like the nested
shell's, invisible (`--headless`, a virtual 1920×1080 monitor). Those with fake services or
screenshots also run [Python helpers](#python-helpers) through uv.

### Smoke test and screenshots

```sh
just smoke                     # checks only
just smoke .dev/panel.png      # checks + screenshots
```

The smoke test checks that the extension reaches `ACTIVE`, that its daemon is running and
that disabling the extension stops the daemon, then prints any JavaScript errors from the
log (`.dev/smoke/shell.log`). With a screenshot path it also saves:

- `.dev/panel-dropdown.png`: the whole screen with the dropdown open;
- `.dev/panel.png`: the top bar with the default config (right box);
- `.dev/panel-reload.png`: the top bar after the test rewrites the config (left box, other
  order), which checks hot reload.

Compare them with the reference in [ui.md](ui.md) after any change to widgets or CSS. The
headless shell uses the Ubuntu session mode, so the panel looks like the real one (Yaru
theme, 1920×1080 at 100 %). The screenshots go through GNOME Shell's screenshot D-Bus API,
which only answers callers that own one of a few well-known bus names;
`scripts/shell-screenshot.py` claims one, which only works on the private bus of the test
session.

Variables of `scripts/smoke-test.sh` check other situations:

```sh
# One option: start the sandbox with a config file, dropdown closed (button unpressed).
printf '[panel]\nstyle = "stats"\n' > .dev/stats.toml
G_STATS_SMOKE_DROPDOWN=0 G_STATS_SMOKE_CONFIG=.dev/stats.toml scripts/smoke-test.sh 7 .dev/stats.png
# Other screens, for changes to the dropdown's size or to the bar geometry.
G_STATS_SMOKE_MONITOR=1366x768 scripts/smoke-test.sh 7 .dev/small.png   # does the dropdown scroll?
G_STATS_SMOKE_SCALE=2 scripts/smoke-test.sh 7 .dev/s200.png             # bars crisp and equal at 200 %?
G_STATS_SMOKE_SCHEME=prefer-dark scripts/smoke-test.sh 7 .dev/dark.png   # dark style readable?
```

`just readme-screenshot` takes the README's picture, `docs/screenshot.png`: the default
setup with the dropdown open, after a minute so the charts are full. The values are live,
except what is private: the daemon runs behind `scripts/screenshot-daemon.py`, which replaces
the IP address, the process names and the interface name, and the battery is the battery
test's fake UPower. Take it again after visible changes to the top bar or the dropdown.

`just smoke-configs` runs the smoke test for every file in `config/tests/` (or `examples`, or
`all`), saving `.dev/configs/<set>-<name>[-dropdown|-reload].png`. Use it after changing
widgets, the dropdown or the CSS.

`G_STATS_SMOKE_SCALE` sets the display scale through Mutter's DisplayConfig D-Bus interface,
as Settings → Displays does (`scripts/shell-display-scale.py`, only on the test session's
private bus); fractional scales work because Ubuntu enables `scale-monitor-framebuffer` by
default. Screenshots are then taken at the scaled size: zoom into the top bar without
smoothing to check that, at 200 %, every bar is equally wide and every edge falls on whole
pixels. At 125 % and 150 % the shell places the chart between pixels, so it is slightly soft
there ([ui.md](ui.md#top-bar)).

The smoke test only checks that the extension runs, not that its values keep updating: a
top bar frozen on its last values would still pass. That case is covered by the unit tests
of `util/guard.ts` (a failing message must not stop the read loop).

### Test hooks

Environment variables that only the headless tests set in gnome-shell's environment:

- `G_STATS_TEST_OPEN_DROPDOWN`: the extension opens the dropdown 3 s after start-up (smoke
  test screenshots).
- `G_STATS_TEST_POWER_PROFILES_BUS=session`: the power mode is read from the session bus
  instead of the system bus, where `scripts/power-saver-test.sh` runs a fake
  power-profiles-daemon. Your real power mode is never read or changed by a test.
- `G_STATS_TEST_UPOWER_BUS=session`: the battery is read from a fake UPower on the session
  bus (`scripts/battery-test.sh`, `scripts/fake-upower.py`) instead of the real one.

### Fixtures

`crates/core/tests/fixtures/<machine>/` holds copies of the kernel files g-stats reads, with
their original paths (`proc/stat`, `sys/devices/system/cpu/cpu0/topology/...`). The first set,
`intel-laptop`, comes from the development machine: an Intel laptop CPU with 4 cores and 8
threads (SMT siblings `N` and `N+4`), `coretemp`, two NVMe drives, an Intel Wi-Fi card and one
fan. To add a machine:

```sh
scripts/capture-fixtures.sh <machine-name>
```

The script anonymizes routing tables with `scripts/anonymize-net-fixtures.py`, using the
documentation address ranges 192.0.2.0/24 and 2001:db8::/32. Review the result before
committing anyway: interface names and counters are kept. Fixtures from other machines are
the cheapest way to support hardware the author does not own.

## Python helpers

A few test tools in `scripts/` are small Python programs, because they serve or call D-Bus
APIs that shell tools cannot: the fake UPower and power-profiles-daemon of
`just battery-test` and `just power-saver-test` (`fake-upower.py`,
`fake-power-profiles.py`), the screenshots and display scaling of the headless shell
(`shell-screenshot.py`, `shell-display-scale.py`), and the anonymizer of
`capture-fixtures.sh` (`anonymize-net-fixtures.py`). `just measure` computes its medians in
Python too. Installing and running g-stats never use Python.

[uv](https://docs.astral.sh/uv/) runs them, as Cargo and npm do for the Rust and TypeScript
code:

- `scripts/pyproject.toml` declares the Python version (3.14 or newer, which Ubuntu 26.04
  ships, so nothing is downloaded) and the one dependency, the D-Bus library
  [dbus-fast](https://github.com/Bluetooth-Devices/dbus-fast), at an exact version.
  `scripts/uv.lock` pins it with hashes. Both are committed.
- `scripts/python.sh <script.py> [args]` runs a helper. uv creates the environment in
  `scripts/.venv` (ignored) on first use and only checks it afterwards; it stops if
  `uv.lock` no longer matches `pyproject.toml`. Python runs in isolated mode (`-I`), so
  nothing outside that environment is imported.
- The test scripts call `scripts/python.sh --sync` before entering their sandbox, which
  moves `XDG_CACHE_HOME`: any download happens once, into your usual uv cache.

To update dbus-fast, change its version in `scripts/pyproject.toml`, run
`uv lock --project scripts`, and then the tests that use it: `just battery-test`,
`just power-saver-test` and `just smoke .dev/panel.png`.

## Debugging

- **Logs:** `just logs` (real session) or the terminal running `just nested`. Add
  `console.log('[g-stats] …')` in the extension (`console.debug` for routine lines); the
  daemon writes to stderr with `eprintln!`.
- **The data:** `just run-daemon` shows exactly what the extension receives. Most "wrong
  number" bugs can be reproduced there, without GNOME.
- **The actors:** in the nested shell, press Alt+F2, type `lg` and press Enter to open
  Looking Glass, GNOME Shell's inspector. Its picker shows the actor tree, style classes and
  sizes of the widgets.
- **Power mode:** `just logs` shows `[g-stats] power mode: power saver` (or `not power
  saver`) and `g-stats-daemon: refreshing every 2000 ms (power saver)` when the mode changes.
  Read the current mode with `powerprofilesctl get`.
- **Battery:** `just logs` shows `[g-stats] battery: discharging (10.7 W)` and the like on
  each state change. Compare the figures with
  `upower -i /org/freedesktop/UPower/devices/DisplayDevice`.
- **Timing:** wrap a function with `GLib.get_monotonic_time()` and log averages, as described
  in [performance.md](performance.md#the-extension-inside-gnome-shell).

## CI and releases

GitHub Actions runs two workflows, in `.github/workflows/`:

| Workflow | When | What |
| --- | --- | --- |
| CI (`ci.yml`) | Every push to `main`, every pull request, and by hand | `just check` (formatting, lints, generated types, tests), up-to-date lock files and a zip that builds; the Rust tests on 1.85, the minimum; then the headless GNOME Shell tests on an Ubuntu 26.04 runner: smoke test with screenshots, install, reload, battery, power saver and the release zip. Their logs and screenshots are kept as the run's `gnome-shell-tests` artifact for two weeks. |
| Release (`release.yml`) | After CI passes on `main`; by hand, to retry | Nothing, unless the commit has a new version with a dated CHANGELOG entry (`scripts/release-plan.sh`). Then: builds `g-stats.zip`, installs it in a headless GNOME Shell (`scripts/package-test.sh`), attests its build provenance, creates the tag `vX.Y.Z` on the tested commit and publishes the release, with the CHANGELOG entry and the install steps as notes (`scripts/release-notes.sh`). |

Each job gets only the permissions it needs (none by default). The actions are pinned to
commit SHAs, and [Dependabot](../.github/dependabot.yml) opens weekly pull requests to update
them, the Rust crates, the TypeScript tools and the Python helpers' library, skipping
versions younger than a week, and new major versions of the GNOME type definitions
(`@girs/*`), which describe the next GNOME release: moving to it is a port, not an update.

### Releasing

1. `just set-version X.Y.Z` writes the new version into every file that carries it
   (`Cargo.toml`, `extension/package.json`, `extension/metadata.json`,
   `scripts/pyproject.toml`, their lock files and the example in `docs/protocol.md`) and
   checks that they agree.
2. In `CHANGELOG.md`, rename `## [Unreleased]` to `## [X.Y.Z] - YYYY-MM-DD` with the day's
   date and add a new empty `## [Unreleased]` above it. At the bottom, point the
   `[Unreleased]` link at `compare/vX.Y.Z...HEAD` and add
   `[X.Y.Z]: https://github.com/ailequal/g-stats/releases/tag/vX.Y.Z`. The date is what asks
   for the release.
3. Run the [release checklist](#release-checklist). `just release-notes` shows the notes
   the release will get.
4. Commit and push to `main`. When CI passes, the Release workflow creates the tag and the
   release by itself: nothing is tagged by hand.

A push whose version is already tagged, or whose CHANGELOG entry is not dated yet, releases
nothing. If the Release workflow fails after CI passed, read its log: a fix in the code is a
new commit on `main`, which CI tests and the workflow then releases (the version is still
unreleased); a passing failure (a network error) only needs **Actions → Release → Run
workflow**, which releases the head of `main` if CI passed for it.

## Release checklist

A release needs CI green (every check and headless test), the checks below, and its dated
`CHANGELOG.md` entry. Run them in the nested shell first, then in the real session:

- [ ] Panel: widgets appear in the configured order; values update every interval; no
      re-flow when digits change.
- [ ] Light and dark: switch Settings → Appearance while g-stats runs; the top bar and the
      dropdown follow at once and stay readable.
- [ ] A desktop (no battery), if one is available: no Battery section or widget; Sensors
      lists the fans in use, not the empty headers. On a laptop, the fan stays listed at
      idle (`0 RPM`).
- [ ] Styles: `panel.style = "gnome"` lines the frames and icons up with the status icons,
      and the arrows light up with traffic; `"stats"` shows the letters and dots. Switching
      applies within about 2 s.
- [ ] Dropdown: opens and closes with mouse and keyboard; detail data appears within about
      one interval and the CPU table within about two.
- [ ] Dropdown buttons: **System Monitor** opens the system monitor; **Edit Configuration**
      creates `~/.config/g-stats/config.toml` if missing (never overwrites) and opens it.
- [ ] Config: edit `config.toml` while running (move box, reorder widgets, change interval);
      the change applies within about 2 s. A syntax error shows in the dropdown and the old
      config stays.
- [ ] Dropdown layout: the same sections in the same order (CPU, Memory, Network, Sensors,
      Battery) whatever the configuration; it fits a 1080p screen without scrolling; no row
      appears or disappears when plugging the charger or switching networks.
- [ ] Battery: add `"battery"` to `panel.widgets`; on battery it shows the watts (compare
      with `upower -i /org/freedesktop/UPower/devices/battery_BAT0`), `+… W` while charging,
      `AC` when plugged in and not charging. The dropdown's Battery section matches GNOME's
      time remaining.
- [ ] Power saver: switch Quick Settings → Power Mode to **Power Saver**; `just logs` shows
      `refreshing every 2000 ms (power saver)` and the top bar updates every 2 s. Back to
      **Balanced**: every second again.
- [ ] Install from scratch on a clean Ubuntu 26.04 account: from a zip built with
      `just package`, the release steps in the [README](../README.md#install) work as
      written (install, log out, enable); `gnome-extensions uninstall` removes it. From
      source, `just install` puts g-stats in the top bar after one log-out without any
      enable step, and `just uninstall` removes it at once.
- [ ] Daemon crash: `pkill -f g-stats-daemon` → restarted after 1 s; five quick kills → ⚠
      with the reason.
- [ ] Disable / enable 10 times: `pgrep g-stats-daemon` shows at most one process; no errors
      in the log.
- [ ] `just reload` after a code change: `just logs` shows the new build id, the change is
      visible, and one daemon runs.
- [ ] Lock and unlock the screen: the daemon stops while locked and restarts on unlock.
- [ ] Suspend and resume: no absurd spike in rates after resume.
- [ ] Load: `stress-ng --cpu 8 --timeout 20s` shows all bars full within about 3 s, and they
      fall back gently afterwards; no stutter in the shell.
- [ ] Smoothing: at idle the CPU bars barely flicker; with `cpu.smoothing = false` they move
      every second.
- [ ] Scaling: at 200 % (Settings → Displays) bars and frames stay sharp and the bars
      equal; at 125 % everything stays readable; on a small screen the dropdown scrolls
      with its buttons visible.

## Conventions

- **Language:** English for code, comments, docs and commit messages.
- **Changelog:** every user-visible change gets an entry under `## [Unreleased]` at the top
  of `CHANGELOG.md` ([Keep a Changelog](https://keepachangelog.com/en/1.1.0/)); at a release
  that heading becomes the version and its date.
- **Versions:** the workspace `version` in `Cargo.toml`, `extension/package.json`,
  `version-name` in `extension/metadata.json` and `scripts/pyproject.toml` move together; a
  test (`crates/daemon/tests/versions.rs`) fails if they differ. After changing the last
  one, run `uv lock --project scripts` so the lockfile records it too.
- **Decisions:** a significant choice gets a short section in [decisions.md](decisions.md):
  what was decided, why, and what it costs.
- **Rust:** `clippy::pedantic` is on and warnings fail `just lint`. No `unsafe` (forbidden
  workspace-wide).
- **TypeScript:** `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, and
  erasable syntax only (no `enum`, no `namespace`), so Node can run the tests directly.
  Relative imports use the `.ts` extension, and `tsc` rewrites them to `.js`. Type checking
  is `tsc`'s; linting and formatting use [oxc](https://oxc.rs/)'s `oxlint` and `oxfmt`
  instead of ESLint and Prettier: they take milliseconds and two small configuration files.
  `oxlint` runs the correctness rules plus the suspicious and perf categories for
  TypeScript, unicorn and import, with warnings as errors. `oxfmt` is pre-1.0 and may
  change its output between versions, so it is upgraded on purpose, in its own commit with
  a full `just fmt`. Generated protocol types are neither linted nor formatted.
- **Python** (test helpers only): run through `scripts/python.sh`, never with the system
  `python3`, so every helper gets the same pinned environment.
- **Extension guidelines:** follow the
  [GNOME review guidelines](https://gjs.guide/extensions/review-guidelines/review-guidelines.html)
  even though the extension is not published there. Create nothing at import time; destroy
  every actor, disconnect every signal and remove every main loop source in `disable()`.
  Avoid synchronous I/O in the shell process.

## Ideas for later

Not planned for a version yet:

- A disk module (I/O rates, filesystem usage).
- An accent color option.
- Wi-Fi card temperatures for cards other than Intel's (`iwlwifi`).
- Sharp bars at fractional scales (125 %, 150 %), by shifting them to whole device pixels
  wherever the shell places the chart.
- A `.deb` package, or a listing on extensions.gnome.org with the daemon shipped
  separately ([why not now](decisions.md#distributed-from-github-under-mit)).
- Dropdown charts as actors instead of Cairo, if their cost while the dropdown is open ever
  matters.
- Showing the interface name in the `network` widget when it is set in the configuration.

# Decisions

The choices that shape g-stats, each with why it was made and what it costs. A new
significant choice gets a section here.

- [A Rust daemon and a thin TypeScript extension](#a-rust-daemon-and-a-thin-typescript-extension)
- [Pipes and JSON lines, not D-Bus](#pipes-and-json-lines-not-d-bus)
- [A TOML file, no settings window](#a-toml-file-no-settings-window)
- [One button, one dropdown](#one-button-one-dropdown)
- [The dropdown is the same for every configuration](#the-dropdown-is-the-same-for-every-configuration)
- [Power mode and battery from GNOME's services](#power-mode-and-battery-from-gnomes-services)
- [A reloadable install](#a-reloadable-install)
- [No GPU monitoring](#no-gpu-monitoring)
- [Distributed from GitHub under MIT](#distributed-from-github-under-mit)

## A Rust daemon and a thin TypeScript extension

GNOME Shell extensions run as JavaScript on the compositor's main thread, and cannot be
written in Rust. TopHat, the closest existing extension, samples there: it reads `/proc`
every 2.5 s, scans every process (including `smaps_rollup`) every 5–60 s and runs `df` every
60 s, and its changelog shows repeated fixes for desktop stutter.

**Decision.** Two processes ([architecture.md](architecture.md)):

- `g-stats-daemon` (Rust, one thread, no async runtime) reads and parses the kernel files,
  computes rates, scans processes and loads the configuration;
- the extension (TypeScript compiled for GJS) starts the daemon, draws what it receives and
  tells it whether the dropdown is open. It never reads kernel files; its only own data are
  the power mode and the battery ([below](#power-mode-and-battery-from-gnomes-services)).

**Why.** Parsing and the garbage it creates stay out of gnome-shell, so the monitor cannot
cause frame drops. The parsers are plain Rust functions tested against real snapshots, and
the daemon runs and is debugged without GNOME (`just run-daemon`).

**Cost.** Two languages and a protocol to keep in step (`ts-rs` generates the TypeScript
types from Rust). The extension supervises a child process
([lifecycle](architecture.md#lifecycle)), and it ships a native binary, which
extensions.gnome.org does not accept ([below](#distributed-from-github-under-mit)).

## Pipes and JSON lines, not D-Bus

**Decision.** The extension starts the daemon with `Gio.Subprocess` and they talk over its
stdin and stdout, one JSON object per line ([protocol.md](protocol.md)). The daemon exits
when stdin closes, and `PR_SET_PDEATHSIG` stops it if gnome-shell dies.

**Why.** A D-Bus service would need a bus name, a library (`zbus`) and probably a systemd
user unit, and could outlive the extension. Pipes need nothing installed or registered:
disabling the extension, logging out or locking the screen stops the daemon, which cannot
be orphaned. JSON is easy to read (`just run-daemon`) and costs microseconds at about 1 KB
per second.

**Cost.** Only the extension can talk to the daemon. Another client would need a D-Bus
interface, which could be added next to the pipes.

## A TOML file, no settings window

**Decision.** One optional file, `$XDG_CONFIG_HOME/g-stats/config.toml`, every key optional
([configuration.md](configuration.md)). There is no GSettings schema and no preferences
window. The daemon is the only parser: it checks the file (unknown keys are errors, ranges
are clamped) and sends the effective configuration to the extension, again after every
change. It notices changes with one `stat()` per refresh, and applies a file once it has
stayed the same for one refresh.

**Why.** The author prefers a dotfile, which can live in a dotfiles repository. One parser
means one source of truth and clear, located errors (`unknown field "per_cor"`). Polling
`stat()` works with editors that replace the file and with a folder created later, which
inotify needs extra care for, and costs about 1 µs per refresh.

**Cost.** No settings window. One, if ever wanted, would have to write the TOML file.

## One button, one dropdown

**Decision.** Every widget lives in one `PanelMenu.Button`, and a click anywhere on it opens
one dropdown with a compact section per module. (Stats on macOS gives each module its own
menu bar item; TopHat gives each its own button.)

**Why.** GNOME's system menu also groups many features behind one indicator. One large
target is easier to hit than four small ones, and keyboard navigation works without extra
code. "Dropdown open" maps directly to the daemon's detail mode, where TopHat counts open
menus. The CPU and memory process tables come from the same process scan, so the combined
dropdown costs no more than a CPU-only one.

**Cost.** A taller dropdown, kept in check with a few rows and at most one chart per
section.

## The dropdown is the same for every configuration

**Decision.** The configuration shapes the top bar only ([ui.md](ui.md#dropdown)). The
dropdown always has every section, in the order people open it for: CPU, Memory (their
process tables next to each other), Network, Sensors, Battery. Each process table has four
rows, grouped by name. A row that does not apply shows `None` or `–` instead of
disappearing, the battery's time is one row (`… left` or `… until full`), and upload and
download share a row. The dropdown only shares the top bar's data settings: the refresh
interval, `network.interface` (which interface is measured) and `sensors.unit` (a unit,
not a layout). A `[dropdown]` section is a configuration error, like any unknown key.

**Why.** It looks the same in every configuration, screenshot and document, and never
changes shape while open. It can be sized for the common screen: 1023 px tall with every
section, so it fits a 1080p screen without scrolling (smaller screens scroll, with the
buttons visible). Five rows per table would not fit.

**Cost.** The process scan cannot be turned off while the dropdown is open (the daemon uses
about 0.9 % of one core then, and scans nothing while it is closed;
[performance.md](performance.md#what-g-stats-costs)). Per-module dropdowns are not planned.

## Power mode and battery from GNOME's services

**Decision.** The extension reads these two itself, through GJS's D-Bus proxies,
asynchronously and only when they change, as GNOME's own Power Mode menu and battery
indicator do:

- `power-profile.ts` follows power-profiles-daemon's `ActiveProfile` and tells the daemon
  whether Power Saver is on (`set_power_saver`); the daemon owns the refresh schedule;
- `battery-watcher.ts` follows UPower's display device and system batteries, and hands the
  figures straight to the widgets.

Everything read from kernel files stays in the daemon.

**Why.** Neither comes cheaply from kernel files. The power mode lives only in
power-profiles-daemon. A fresh battery reading from sysfs costs about 2.5 ms of CPU on the
reference ThinkPad (an ACPI call into the embedded controller), while UPower, which GNOME
already runs for its battery icon, publishes the same values about every 30 s
([data-sources.md](data-sources.md#battery)). Reading them in the daemon would add a D-Bus
library and a second event source to a loop that otherwise only waits on stdin, and it
would poll what the services push. This way nothing runs between changes, and the battery
figures are the ones GNOME shows.

**Cost.** The extension is more than a renderer: it runs two small watchers, without file
I/O or parsing, destroyed in `disable()` like everything else. Without power-profiles-daemon
the mode counts as "not Power Saver"; without UPower, or on a desktop, the battery widget and
section stay hidden. The headless tests replace both services with fakes on a private bus
([test hooks](development.md#test-hooks)).

## A reloadable install

On Wayland GNOME Shell cannot restart within a session, and it imports an extension's code
once per session, so disabling and enabling keeps running the old code. Every update, and
every code change checked on the real desktop, would need a log-out.

**Decision.** `just install` installs a small loader as the extension's `extension.js`, and
each build in its own folder; on enable the loader starts the newest build
([how it works](development.md#the-reloadable-layout)). The install by hand and
`just package` keep the standard layout, without the loader.

**Why.** No log-out after the first install, for any update or change installed with
`just`.

**Cost.** Each reload leaves the previous build's code in gnome-shell's memory until the
next log-in (a few hundred kB). The installed layout differs from the packaged one, so the
tests cover both (the smoke tests the packaged one, `just reload-test` the installed one).
Replacing a standard-layout install with `just install` needs one log-out.

## No GPU monitoring

A GPU section was prototyped for Intel's `i915` driver: engine usage from DRM fdinfo (the
per-process GPU time GNOME's Resources app reads) and the clock from sysfs. It was accurate
on the reference ThinkPad, but each other GPU family needs its own code: Intel's newer `xe`
driver reports usage in another format and its clock in other files, AMD's `amdgpu` keeps
its clock elsewhere and a sleeping discrete GPU can be woken by reading it, NVIDIA's
proprietary driver may not report per-process usage at all, and laptops with two GPUs need
rules for which one to show.

**Decision.** g-stats shows no GPU figures, and the sensor list skips the devices of GPU
drivers (`amdgpu`, `nouveau`, `radeon`), which exist only for discrete GPUs and could wake
one.

**Why.** Each case needs hardware to test on, which the project does not have, and untested
support would show wrong or empty values on exactly the machines where people would look.
Nothing in g-stats can wake a discrete GPU, and the dropdown does less work (the prototype
cost about 1.6 ms of CPU per second while it was open).

**Cost.** For GPU figures, use GNOME's Resources app or `intel_gpu_top`.

## Distributed from GitHub under MIT

**Decision.** The source is published at `github.com/ailequal/g-stats`, under the MIT
license, with the UUID `g-stats@ailequal.github.io`. Each release carries `g-stats.zip`,
the extension with its daemon, which users install with `gnome-extensions install`; GitHub
Actions builds it on Ubuntu 26.04, tests it in GNOME Shell and publishes it
([releasing](development.md#releasing)). Building from source stays possible
([installation.md](installation.md)).

**Why.** extensions.gnome.org's review guidelines say extensions "MUST NOT include binary
executables or libraries", which rules out the daemon. MIT is possible because no code or
icons come from TopHat, which inspired g-stats and is GPL-3.0; that must stay true.

**Cost.** No automatic updates through the Extensions app. Publishing on
extensions.gnome.org would need the daemon distributed separately, for example as a distro
package the extension finds.

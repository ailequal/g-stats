# Troubleshooting

Most problems are visible in GNOME Shell's log. Follow it, filtered to g-stats, with:

```sh
just logs
# or, without the repository:
journalctl --user -f -o cat _COMM=gnome-shell | grep -i g-stats
```

Extension messages start with `[g-stats]`. Messages from the data collector start with
`g-stats-daemon:`.

## The installation stops with "Cannot install"

This concerns installing from source. (A release needs no build tools: see
[installation.md](installation.md#from-a-release-recommended).) `just install` checks the
platform first (`just preflight` runs the same check alone; the install
[without `just`](installation.md#3-install-without-just) skips it). Each
`FAIL` line names the problem: GNOME Shell other than version 50, or a build tool missing or
too old. Install `git`, `curl`, `build-essential` and `just` with `apt`, Rust with
[rustup](https://rustup.rs) (`rustup update` if it is too old), and Node.js with
`nvm install` in the g-stats folder (if `node` is still too old in a new
terminal, make the LTS release nvm's default: `nvm alias default lts/*`); see
[installation.md](installation.md#1-install-the-build-tools). `warn` lines do not stop the
install: they only say that the machine differs from the one supported setup, Ubuntu 26.04
LTS with GNOME Shell 50.1.

## The widgets do not appear after installing

1. **Log out and back in once.** GNOME Shell only discovers newly installed extensions when
   it starts ([installation.md](installation.md#4-log-out-and-back-in-first-install-only)).
2. Check that the shell sees the extension:
   ```sh
   gnome-extensions info g-stats@ailequal.github.io
   ```
   - "doesn't exist": the shell has not rescanned yet (step 1), or the files are not in
     `~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io/`.
   - `State: INACTIVE`: it is switched off (an install without `just` starts that way).
     Enable it with `gnome-extensions enable g-stats@ailequal.github.io`, `just enable`, or
     the Extensions app.
   - `State: ERROR` or `OUT OF DATE`: see below.
3. Make sure user extensions are not switched off globally, either in the Extensions app or
   with `gsettings get org.gnome.shell disable-user-extensions` (must be `false`).

## State is `OUT OF DATE`

The running GNOME Shell is not version 50. g-stats only declares support for GNOME Shell 50;
see [installation.md](installation.md#supported-platform).

## State is `ERROR`

The extension failed to load. `gnome-extensions info` and `just logs` show the JavaScript
error. Run `just reload` to reinstall and restart it (without `just`: build and copy again);
if the state stays `ERROR`, log out and back in. If the error persists, open an issue with the log.

## A ⚠ sign next to the widgets

The data collector stopped and could not be restarted. The dropdown's first line gives the
reason. Check that the binary exists and runs on its own:

```sh
~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io/bin/g-stats-daemon --once
```

It should print a few lines of JSON. If it reports an error, that is the cause. "Daemon
speaks protocol X, extension expects Y" means the extension and the daemon come from
different builds: run `just reload` (without `just`: build and copy again, then log out and
back in).

## The widgets look faded

The data collector exited and is being restarted (after 1, 2, 5, 10, then 30 seconds). If it
keeps failing, the ⚠ case above follows. The log says why it exited.

## A saved configuration change does not apply

Changes apply within about 2 seconds of saving (4 in Power Saver mode), with no command. If
nothing happens:

1. Check the location: exactly `~/.config/g-stats/config.toml` (or
   `$XDG_CONFIG_HOME/g-stats/config.toml`). **Edit Configuration** always opens the right
   file.
2. Open the dropdown: a "Configuration not applied" line means the file has an error (next
   section).
3. If the option came with a recent update, finish the update: log out and back in after
   installing a release or a build made by hand (with `just`, run `just install`). The
   session may still run the older code, which does not know the option yet.

## The dropdown says "Configuration not applied"

`config.toml` has an error. The message names the line and the problem, such as an unknown
key with the list of valid ones. g-stats keeps running with the last valid settings (the
defaults if the file was broken at start-up). Fix the file and save: the message disappears
within about two seconds. You can also check a file from the terminal:

```sh
g-stats-daemon --config ~/.config/g-stats/config.toml --once
```

Run it from the extension's `bin/` directory, or as `target/release/g-stats-daemon` in the
repository. Problems appear on the first lines.

## The temperature shows `–°`

No supported CPU temperature sensor was found. g-stats reads Intel `coretemp` and AMD
`k10temp`/`zenpower` hwmon devices. See which ones your machine has with:

```sh
grep . /sys/class/hwmon/hwmon*/name
```

Sensors reading an impossible value (0 °C or less, 125 °C or more) count as missing: they
exist but measure nothing. Virtual machines usually have no CPU sensor at all, or such
placeholders. To save space, remove `"sensors"` from `panel.widgets`.

## An SSD is missing from Sensors

NVMe drives are always listed. SATA SSDs report their temperature through the `drivetemp`
kernel module, which Ubuntu ships but does not load. To load it now and at every boot (this
needs `sudo`, and is your choice: g-stats itself never needs root):

```sh
sudo modprobe drivetemp
echo drivetemp | sudo tee /etc/modules-load.d/drivetemp.conf
```

Close and reopen the dropdown: the drive appears as `SSD sda`. Hard disks are left out on
purpose: reading their temperature can wake them from standby or keep them spinning.

## A fan is missing from Sensors

Laptop fans are always listed (`0 RPM` while they stand still). On a desktop motherboard,
which reports every fan header, most of them empty, only fans that spin or that the firmware
labels are listed: a fan that was stopped when the dropdown opened (many stop at idle)
appears the next time the dropdown is opened while it spins.

## Network shows `Offline`, or 0 KB/s while traffic flows

In the default `interface = "auto"` mode, g-stats measures the interface that holds the
default route. Without a default route it reports `Offline`. If your traffic goes through
another interface, name it in the configuration:

```toml
[network]
interface = "enp3s0"   # yours: see `ip -br link`
```

## An update does not seem to apply

- **Installed with `just`:** `just install` restarts g-stats with the new build, and
  `just logs` shows `[g-stats] dev loader: running build <id>` with the new id. If that line
  never appears, the session is still running an earlier install made by hand or from a
  zip: log out and back in once; after that, updates apply at once
  ([development.md](development.md#the-reloadable-layout)).
- **From a release, or without `just`:** log out and back in after installing the new zip
  or copying the new build. GNOME Shell keeps the code it loaded until the next log-in.
  `gnome-extensions info g-stats@ailequal.github.io` shows the version the session loaded at
  its log-in, which is the new one once the update applies.

A configuration change (such as `panel.style`) needs no restart, but it only takes effect if
the running code knows the option: after an update, finish the update first.

## Power Saver mode does not slow the refresh

`just logs` should show `[g-stats] power mode: power saver` and
`g-stats-daemon: refreshing every 2000 ms (power saver)` when you switch to Power Saver.

- `[g-stats] power mode unavailable`, or no power mode line at all: power-profiles-daemon is
  not running (`powerprofilesctl get` fails). Without it g-stats always uses `interval_ms`.
- The mode line appears but no `refreshing every` line: `power_saver_interval_ms` is `0`, or
  not slower than `interval_ms`, so there is nothing to change.

## The battery widget or section is missing

Both appear only on machines with a battery that UPower reports, the same source as GNOME's
battery icon. Check with `upower -i /org/freedesktop/UPower/devices/DisplayDevice`. The
widget is not in the default list either: add `"battery"` to `panel.widgets`. A log line
`[g-stats] battery: UPower unavailable` means UPower is not running. Values change about every
30 s, at UPower's pace, so a fresh plug-in can take that long to show.

## There is no GPU information

That is by design: g-stats does not monitor GPUs
([why](decisions.md#no-gpu-monitoring)). GNOME's Resources app shows GPU usage.

## The log says "error while handling a daemon message"

A bug in g-stats' own interface code. g-stats keeps running and logs the error at most once
a minute (with the number of repeats); the part of the display that failed may stay stale.
Please open an issue with that log line and its stack trace.

## The dropdown's process list shows "Measuring…"

CPU shares need two readings, about a second apart. This is normal right after opening the
dropdown.

# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.2] - 2026-12-22

The extension itself is the same as in 1.0.1.

### Removed

- The Dependabot configuration that opened weekly pull requests to update the dependencies
  and the pinned GitHub Actions.

## [1.0.1] - 2026-12-20

### Fixed

- Temperature sensors that measure nothing are no longer shown. Some sensors exist without
  a real reading: virtual machines' NVMe drives report -273 °C (0 K) or 0 °C, and some
  firmware uses 127 °C for "invalid". A temperature of 0 °C or less, or of 125 °C or more,
  now leaves that sensor out of the top bar and the dropdown.

## [1.0.0] - 2026-12-20

The first release: a lightweight system monitor for the GNOME Shell top bar, inspired by
Stats for macOS. Developed and tested on Ubuntu 26.04 LTS with GNOME Shell 50 (Wayland).

### Added

- **Top bar** widgets, in a configurable order and position:
  - network speed: upload over download, with activity markers;
  - memory and CPU bar charts, one bar per physical core (SMT siblings merged), with
    steadier bars that rise quickly and fall gently (`cpu.smoothing`);
  - CPU temperature (average of the cores, or the package sensor), in °C or °F;
  - battery power draw in watts (optional).
- **Two looks for the top bar** (`panel.style`): `"gnome"`, sized like the top bar's own
  icons, and `"stats"`, like Stats on macOS. Both follow the theme's colors, in light and
  dark style alike.
- **Dropdown**, the same for every configuration, with a fixed section for each module:
  - CPU: usage split, one-minute chart, frequency, load, uptime, top processes;
  - Memory: used, swap, pressure, top processes;
  - Network: upload and download, one-minute chart, addresses, Wi-Fi signal, totals;
  - Sensors: CPU, NVMe and SATA SSDs, Intel Wi-Fi card, fans;
  - Battery, on laptops: power draw, time left or until full, health and charge cycles.

  Rows that do not apply show `None` or `–`, so the layout never jumps. It fits a 1080p
  screen and scrolls on smaller ones, with buttons for the system monitor and the
  configuration file always visible.
- **Configuration** in one optional TOML file, `~/.config/g-stats/config.toml`, applied live
  when saved; mistakes are shown in the dropdown with their line, and the last valid
  settings stay in effect. Commented defaults (`config/default.toml`) and ready-made
  examples (`config/examples/`).
- **Low cost**: a small single-threaded Rust daemon (`g-stats-daemon`) reads `/proc` and
  `/sys` and streams the values to the extension, which only draws. About 0.7 % of one CPU
  core in all with the default configuration; details are read only while the dropdown is
  open, and refreshing slows to every 2 s in GNOME's Power Saver mode
  (`power_saver_interval_ms`). The daemon stops while the screen is locked.
- **Resilience**: the daemon is restarted with a backoff if it stops, with dimmed widgets
  meanwhile and a ⚠ if it stops for good.
- **Desktops** work too: no battery parts without a battery, and only the fans in use from a
  motherboard's fan headers.
- **Releases** on GitHub: `g-stats.zip`, ready to install with `gnome-extensions install`
  and nothing else, with its SHA-256 checksum and a signed build provenance attestation.
  GitHub Actions tests every push (including headless GNOME Shell sessions on Ubuntu 26.04)
  and publishes a release, tag included, when a new version is dated in this file.
- **Install, update and removal from source** with one command each: `just install`
  (checks the platform, builds, installs and turns g-stats on), `just uninstall`, and
  `just purge` (which also removes the configuration).
- **No root, no network**: g-stats makes no network requests and runs no privileged code. The
  battery and the power mode come from GNOME's own services (UPower, power-profiles-daemon).

### Known limitations

- No GPU monitoring ([why](docs/decisions.md#no-gpu-monitoring)).
- The dropdown is not configurable; only the top bar is.
- No hard disk temperatures; SATA SSDs need the `drivetemp` kernel module.
- Tested only on Ubuntu 26.04 LTS.

[Unreleased]: https://github.com/ailequal/g-stats/compare/v1.0.2...HEAD
[1.0.2]: https://github.com/ailequal/g-stats/releases/tag/v1.0.2
[1.0.1]: https://github.com/ailequal/g-stats/releases/tag/v1.0.1
[1.0.0]: https://github.com/ailequal/g-stats/releases/tag/v1.0.0

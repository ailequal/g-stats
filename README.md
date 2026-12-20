# g-stats

A lightweight system monitor for the GNOME Shell top bar, inspired by
[Stats](https://github.com/exelban/stats) for macOS.

> **AI usage disclosure**: This codebase was written with LLM-based tools. It is reviewed and tested, but bugs and odd patterns are possible. Review before relying on it in production.

<p align="center">
  <img src="docs/screenshot.png" width="480" alt="The g-stats widgets in the GNOME top bar (network speed, memory, CPU cores, temperature) with the dropdown open below them: sections for CPU, memory, network, sensors and battery, with history charts and top processes">
</p>

<p align="center"><sub>The default setup on Ubuntu 26.04, with no configuration file, in the light style.
The dark style is supported too: g-stats follows Settings → Appearance.</sub></p>

- **Top bar:** network speed (upload over download), memory, one bar per CPU core, and CPU
  temperature. The style is compact and monochrome, sized like the top bar's own icons, and
  follows the theme's colors, in light and dark style alike. A Stats-like look (stacked
  `RAM`/`CPU` letters, network dots) is one setting away: `style = "stats"`. The style
  changes only the top bar.
- **Dropdown** (click the widgets): one compact section each for CPU, memory, network,
  sensors and, on laptops, the battery (power draw in watts, time left, health), with
  one-minute history charts and the top processes. It is the same for every configuration
  and fits a 1080p screen. Buttons open the system monitor and the configuration file.
- **Configured with one optional text file**, applied live when you save it: what the top
  bar shows, where, and how. There is no settings window.
- **Light:** about 0.7 % of one CPU core in all, and 3 MB of memory for its data collector. A
  small Rust program collects the data outside GNOME Shell; the extension only draws, and
  changes the screen only when a value visibly changes. In GNOME's Power Saver mode it
  refreshes every 2 seconds instead of every second, automatically.

## Supported setup

g-stats supports **one setup, the only one it is tested on**:

| | |
| --- | --- |
| Distribution | **Ubuntu 26.04 LTS** |
| Desktop | **GNOME Shell 50.1**, Wayland session |
| Architecture | x86_64 |

Other distributions with GNOME Shell 50 may work, but they are untested and unsupported.
Other GNOME Shell versions refuse to load it. Laptops and desktops both work.

## Requirements

**To install and run it,** the supported setup above is all g-stats needs. Each
[release](https://github.com/ailequal/g-stats/releases) is ready to install, and everything
else it uses comes with Ubuntu's desktop: GNOME's battery and power mode services (UPower and
power-profiles-daemon), its extension tools (`gnome-extensions`), and `wget`. No root, no
build tools, no Python or Node.js.

**To build it from source instead,** you need these tools, once:

| Tool | Version | From | What for |
| --- | --- | --- | --- |
| `git` | any | `apt` | Getting the source and its updates |
| `curl` | any | `apt` | Installing Rust and nvm |
| `build-essential` | any | `apt` | The C linker Rust needs |
| Rust (`rustc`, `cargo`) | 1.85 or newer | [rustup](https://rustup.rs), Rust's official installer ([docs](https://www.rust-lang.org/tools/install)) | Building the data collector |
| [nvm](https://github.com/nvm-sh/nvm) and Node.js (`node`, `npm`) | the current LTS release, 26 or newer | nvm | Compiling the extension's TypeScript; Node.js does not run afterwards |
| `just` | any recent | `apt` | Optional: one command to install, update and remove. Without it, the same steps are typed by hand |

`just install` checks the platform and these versions before it starts. Developing and
testing g-stats take a few more tools, listed in
[docs/development.md](docs/development.md#toolchain).

## Install

Download the latest release and install it, in a terminal:

```sh
wget -O g-stats.zip https://github.com/ailequal/g-stats/releases/latest/download/g-stats.zip
gnome-extensions install --force g-stats.zip
```

**Then log out and back in once** (GNOME Shell discovers new extensions only when it
starts), and turn g-stats on:

```sh
gnome-extensions enable g-stats@ailequal.github.io
```

or with its switch in the **Extensions** app. It appears at the right of the top bar.
Everything stays in your home folder. To verify the download first:
[installation.md](docs/installation.md#verifying-a-download).

### From source

The alternative: build g-stats on your machine, with the [tools above](#requirements).
Installed this way with `just`, later updates apply without logging out.

```sh
sudo apt install git curl build-essential just
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust; skip if you have rustup
. "$HOME/.cargo/env"      # load Rust in this terminal (new terminals do it by themselves)
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.42.0/install.sh | bash   # skip if you have nvm
\. "$HOME/.nvm/nvm.sh"    # load nvm in this terminal (new terminals do it by themselves)
git clone https://github.com/ailequal/g-stats.git
cd g-stats
nvm install               # the current Node.js LTS, as .nvmrc asks
just install              # checks the platform, builds, installs and turns g-stats on
```

Then log out and back in once; g-stats appears in the top bar by itself. The same build
without `just`, step by step: [installation.md](docs/installation.md#3-install-without-just).

### Update

| From a release | From source, with `just` |
| --- | --- |
| The same two commands with the new release, then log out and back in. It stays enabled. | `git pull`, `nvm install`, `just install` in the `g-stats` folder: the new version runs at once, no log-out |

### Uninstall

| However it was installed | From source, with `just` |
| --- | --- |
| `gnome-extensions uninstall g-stats@ailequal.github.io`, then `rm -rf ~/.config/g-stats` to remove your configuration too | `just uninstall` (keeps your configuration) or `just purge` (removes it too) |

Both stop g-stats and remove it from the top bar at once. Every step, what gets installed
where, and building without `just`: [docs/installation.md](docs/installation.md). If
something does not show up: [docs/troubleshooting.md](docs/troubleshooting.md).

## Configuration

Everything works without configuration. To change something:

1. Click the widgets and choose **Edit Configuration**. This creates
   `~/.config/g-stats/config.toml` with every option commented, and opens it.
2. Change a value and save. It applies within about 2 seconds: no restart, no command, no
   log-out. Deleting the file brings back the defaults the same way.

For example:

```toml
interval_ms = 2000          # refresh every 2 s instead of every second

[panel]
box = "left"                # move g-stats to the left of the top bar
widgets = ["cpu", "sensors"]

[sensors]
unit = "fahrenheit"
```

The file is [TOML](https://toml.io), and can also be a symbolic link into your dotfiles. A
mistake is shown at the top of the dropdown, and the previous settings stay in effect until
it is fixed. How to change it, every option, and examples:
[docs/configuration.md](docs/configuration.md); ready-made files to copy:
[config/](config/README.md).

## Known limitations

- **One supported setup:** Ubuntu 26.04 LTS with GNOME Shell 50.1 (see above).
- **No GPU monitoring:** each GPU driver needs its own code and hardware to test it on.
  GNOME's Resources app shows the GPU ([why](docs/decisions.md#no-gpu-monitoring)).
- **The dropdown is not configurable:** only the top bar is. Every configuration gets the
  same dropdown, with every section
  ([why](docs/decisions.md#the-dropdown-is-the-same-for-every-configuration)).
- **No hard disk temperatures:** reading them can wake a sleeping disk. SATA SSDs need the
  `drivetemp` kernel module, which Ubuntu does not load by default
  ([how to load it](docs/troubleshooting.md#an-ssd-is-missing-from-sensors)).
- **No per-process network traffic:** on Linux it needs root or eBPF.

## How it works

- **`g-stats-daemon`** (Rust) reads `/proc` and `/sys` and streams the values as one JSON
  line per second. It is single-threaded, idles between ticks, and uses about 0.1 % of one
  core and 3 MB of memory. Drawing in GNOME Shell adds about 0.6 %.
- **The extension** (TypeScript compiled to JavaScript) starts the daemon, draws the widgets
  and the dropdown, and stops the daemon when it is disabled or the screen is locked. The
  power mode and the battery come from GNOME's own services (power-profiles-daemon and
  UPower), over D-Bus.

g-stats makes no network requests and runs no privileged code. See
[docs/architecture.md](docs/architecture.md) and the
[measurements](docs/performance.md).

## Development

`just` lists every task. `just check` runs formatting, lints and tests. `just smoke` and
`just nested` run the extension in a throwaway GNOME Shell, and `just reload` applies any
change to your own session without logging out. The headless tests also use a few Python
helpers, which [uv](https://docs.astral.sh/uv/) runs in a pinned environment. GitHub Actions
runs every check and the headless tests on each push, and publishes a release by itself when
a new version is dated in the CHANGELOG ([releasing](docs/development.md#releasing)). Start with
[docs/development.md](docs/development.md). All documentation is indexed in
[docs/](docs/README.md).

## License

[MIT](LICENSE)

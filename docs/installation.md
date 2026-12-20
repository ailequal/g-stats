# Installation

Every step of installing, updating and removing g-stats; the short version is in the
[README](../README.md#install). There are two ways:

- **[From a release](#from-a-release-recommended)** (recommended): download the ready-made
  extension and install it. Nothing to build, no tools to install.
- **[From source](#from-source)**: build it on your machine, [with `just`](#3-install-with-just-recommended)
  (one command, and later updates apply without logging out) or
  [without `just`](#3-install-without-just) (the same steps typed by hand).

All are tested end to end: the release zip by `just package-test` (and by the release
workflow, before it publishes), the source install by `just install-test`.

## Supported platform

g-stats supports **one setup, the only one it is developed and tested on**:

| | Version |
| --- | --- |
| Distribution | Ubuntu 26.04 LTS |
| Desktop | GNOME Shell 50.1, Wayland session |
| Architecture | x86_64 |

These instructions are checked only there. Other distributions running GNOME Shell 50 may
work, since g-stats only uses standard kernel interfaces (`/proc`, `/sys`), public GNOME
Shell APIs, and the D-Bus services GNOME itself relies on (UPower, power-profiles-daemon),
but they are untested and unsupported. Other GNOME Shell versions are refused by the shell
(`shell-version` in `metadata.json` lists only `50`). Laptops and desktops both work
(without a battery, the battery parts simply do not appear). Hardware support depends on the
kernel drivers: see [data-sources.md](data-sources.md) for what is read and which sensors are
recognized.

## What gets installed

Everything stays in your home directory; nothing needs root, and no system file, service or
package is added.

| What | Where |
| --- | --- |
| The extension (JavaScript, stylesheet, icons) | `~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io/`. From a release or built by hand, the files are directly in that folder; with `just`, each installed version is in `builds/<id>/` behind a small loader, so updates apply without a log-out ([why](development.md#the-reloadable-layout)) |
| The data collector, `g-stats-daemon` | `bin/` in the extension directory |
| "Enabled" setting | `g-stats@ailequal.github.io` in GNOME's `org.gnome.shell enabled-extensions` list, as for any enabled extension |
| Your configuration (optional, created only when you ask for it) | `~/.config/g-stats/config.toml` |

The daemon runs as your user, only while the extension is enabled. It makes **no network
requests** and sends no telemetry: it only reads local kernel files. The extension also
reads the power mode and the battery from the local services behind GNOME's own indicators
(power-profiles-daemon and UPower).

## From a release (recommended)

Each [release](https://github.com/ailequal/g-stats/releases) has two files: `g-stats.zip`,
the extension with its data collector already built, and `SHA256SUMS`, its checksum. They are
built and tested by the project's release workflow on Ubuntu 26.04
([how](development.md#releasing)). Nothing else is needed: `wget` and the GNOME extension
tools come with Ubuntu.

### 1. Download and install

```sh
wget -O g-stats.zip https://github.com/ailequal/g-stats/releases/latest/download/g-stats.zip
gnome-extensions install --force g-stats.zip
```

The link always points to the latest release; the [releases page](https://github.com/ailequal/g-stats/releases)
has every version, which you can also download with the browser. `gnome-extensions install`
unpacks the zip into `~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io/`;
`--force` replaces an earlier copy. The zip can then be deleted.

### 2. Log out and back in, then turn it on

GNOME Shell discovers extensions only when it starts, and on Wayland it cannot be restarted
on its own, so **log out and log back in once**. Then turn g-stats on:

```sh
gnome-extensions enable g-stats@ailequal.github.io
```

or with its switch in the **Extensions** app. It appears at the right of the top bar, and
stays on at every later log-in.

Extensions installed from extensions.gnome.org skip the log-out because the shell downloads
and loads them itself. That path is reserved for extensions hosted there, and g-stats is not:
it bundles a native binary, which that site does not accept
([why](decisions.md#distributed-from-github-under-mit)).

### Verifying a download

Optional, before installing. In the folder with `g-stats.zip`, download the checksums of the
same release and compare:

```sh
wget -O SHA256SUMS https://github.com/ailequal/g-stats/releases/latest/download/SHA256SUMS
sha256sum -c SHA256SUMS    # g-stats.zip: OK
```

Each zip also carries a signed build provenance attestation, which proves that it was built
from this repository by its release workflow. With the GitHub CLI (`sudo apt install gh`,
then `gh auth login`):

```sh
gh attestation verify g-stats.zip --repo ailequal/g-stats
```

## From source

### 1. Install the build tools

`git`, `curl`, the C compiler and linker Rust needs (`build-essential`) and `just` come from
Ubuntu's own packages:

```sh
sudo apt install git curl build-essential just
```

(Without `just`, leave it out.) Rust comes from [rustup](https://rustup.rs), Rust's official
installer, which installs the current stable release into your home folder (`~/.cargo` and
`~/.rustup`) and keeps it up to date with `rustup update`. If you do not have it yet, run
its script and accept the default installation, then load Rust in the open terminal (new
terminals load it by themselves). See Rust's
[installation guide](https://www.rust-lang.org/tools/install) for details:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
. "$HOME/.cargo/env"
```

Node.js comes from [nvm](https://github.com/nvm-sh/nvm), because g-stats is built with the
current Node.js LTS release and Ubuntu's `nodejs` package is older. If you do not have nvm
yet, install it with its own script, then load it in the open terminal (new terminals load
it by themselves):

```sh
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.42.0/install.sh | bash
\. "$HOME/.nvm/nvm.sh"
```

Node.js itself is installed in the next step, from the g-stats folder.

| Tool | Version | Source |
| --- | --- | --- |
| Rust (`rustc`, `cargo`) | 1.85 or newer (rustup installs the current stable release) | [rustup](https://rustup.rs) |
| Node.js (`node`, `npm`) | the current LTS release (26 at the time of writing); 26 or newer is required | nvm, from `.nvmrc` |
| `just` | any recent (Ubuntu 26.04 ships 1.45); not needed without `just` | `apt` |
| `git`, `curl`, `build-essential` | any | `apt` |

Node.js only runs the TypeScript compiler at build time; nothing of it is installed with the
extension. The tools for developing and testing g-stats are listed in
[development.md](development.md#toolchain); installing does not need them.

### 2. Get the source

```sh
git clone https://github.com/ailequal/g-stats.git
cd g-stats
nvm install
```

`nvm install` reads `.nvmrc` (`lts/*`), installs the current Node.js LTS release if it is
missing, and switches this terminal to it. To use it in new terminals too, make it nvm's
default once: `nvm alias default lts/*`. Keep this folder: updating and uninstalling run
from it. To build the latest release instead of the latest code, check out its tag:
`git checkout "$(git describe --tags --abbrev=0)"`.

### 3. Install with `just` (recommended)

```sh
just install
```

This one command:

1. **Checks the platform** (`just preflight`, which you can also run on its own). GNOME
   Shell 50 and the minimum tool versions are required: the install stops with a clear
   message if one is missing. Anything that only differs from the tested platform (another
   distribution, an X11 session, another architecture) prints a warning and continues. On
   the tested platform it prints something like:
   ```
   Checking the platform (g-stats is tested only on Ubuntu 26.04 LTS):
     ok    Ubuntu 26.04 LTS
     ok    GNOME Shell 50.1
     ok    Wayland session
     ok    x86_64
     ok    Rust 1.100.1
     ok    C linker (cc)
     ok    Node.js 26.15.1
   Ready.
   ```
2. **Downloads the pinned TypeScript tools** into `extension/node_modules`, the first time
   only (`just setup` does the same on its own).
3. **Builds** the daemon (Rust, release mode) and the extension (TypeScript). The first
   build takes a few minutes; later ones are quick.
4. **Copies** the result into `~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io/`.
5. **Turns it on.** On a first install the running shell does not know the extension yet,
   so it is added to GNOME's list of enabled extensions and starts at the next log-in. When
   g-stats is already running, it is restarted with the new version at once.

### 3. Install without `just`

The same build and copy as `just install`, typed by hand from the `g-stats` folder. Only the
platform check and the "turn it on" step are left out, and the result uses the plain
extension layout, without the loader that applies updates without a log-out.

```sh
# Build the daemon (Rust, release mode).
cargo build --release --locked -p g-stats-daemon
# Download the pinned TypeScript tools and compile the extension into build/extension.
rm -rf build/extension
(cd extension && npm ci && npx tsc -p tsconfig.json)
# Assemble the extension folder: protocol types and the loader are not part of it.
rm -rf build/extension/generated build/extension/dev-loader.js
cp extension/metadata.json extension/stylesheet.css LICENSE build/extension/
cp -r extension/icons build/extension/
install -Dm755 target/release/g-stats-daemon build/extension/bin/g-stats-daemon
# Copy it into place, replacing any earlier copy.
mkdir -p ~/.local/share/gnome-shell/extensions
rm -rf ~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io
cp -r build/extension ~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io
```

Then log out and back in (next step), and turn it on:

```sh
gnome-extensions enable g-stats@ailequal.github.io
```

or with the switch in the **Extensions** app. Unlike `just install`, nothing is enabled in
advance: before the log-out the shell does not know the extension yet, so
`gnome-extensions enable` would fail.

### 4. Log out and back in (first install only)

As for a release: GNOME Shell discovers extensions only when it starts, so **log out and log
back in once** after the first install. Installed with `just`, g-stats then starts by
itself, at the right of the top bar, and later updates do not need this; installed without
`just`, turn it on now as shown above.

## Check that it runs

```sh
gnome-extensions info g-stats@ailequal.github.io    # State: ACTIVE
```

The **Extensions** app (or **Extension Manager**) also lists g-stats, with a switch to turn it
off and on; `gnome-extensions disable` and `enable` (or `just disable` and `just enable`) do
the same from the terminal. If the widgets do not show up, see
[troubleshooting.md](troubleshooting.md).

## Configure (optional)

The defaults need no configuration file. To change something, click the widgets and choose
**Edit Configuration**, edit `~/.config/g-stats/config.toml` and save: the change applies
within about 2 seconds, without restarting anything. See
[configuration.md](configuration.md#changing-the-configuration) and the ready-made
[examples](../config/README.md).

## Updating

### From a release

Download and install the new release with the same two commands as the
[first time](#1-download-and-install), then log out and back in: GNOME Shell keeps running
the code it loaded until the next log-in. g-stats stays enabled; no `enable` is needed.
The [releases page](https://github.com/ailequal/g-stats/releases) lists what changed.

### From source, with `just`

```sh
cd g-stats
git pull
nvm install     # moves to a newer Node.js LTS, if there is one
just install    # builds, installs and restarts g-stats: no log-out
```

When g-stats is running, `just install` restarts it with the new version at once;
`just logs` shows `[g-stats] dev loader: running build <id>` with the new id. (`just reload`
does the same without the platform check.) Configuration changes need not even that: they
apply when you save the file.

One exception: if g-stats was installed from a release, from a zip or without `just` before,
the first `just install` needs one log-out. Until then the session keeps running the earlier
version, so the bar works but the changes do not appear.

### From source, without `just`

```sh
cd g-stats
git pull
nvm install
```

Then run the build and copy commands of [step 3](#3-install-without-just) again, and log out
and back in. It stays enabled; no `enable` is needed.

## Uninstalling

### However it was installed

These work for every kind of install, and need no `g-stats` folder:

```sh
gnome-extensions uninstall g-stats@ailequal.github.io   # stops it and deletes its folder
rm -rf ~/.config/g-stats                               # optional: your configuration
```

`gnome-extensions uninstall` is what the Extensions app's **Uninstall** button does: the
running shell unloads g-stats at once and its folder is deleted. Its name stays in GNOME's
list of enabled extensions, which is harmless: if you install g-stats again, it starts
enabled after the log-out (`just uninstall` cleans that list too). Installing it again later
needs one log-out, as the first time.

### From source, with `just`

From the `g-stats` folder:

```sh
just uninstall    # removes g-stats, keeps your configuration
just purge        # removes g-stats and your configuration
```

| | `just uninstall` | `just purge` |
| --- | --- | --- |
| Stops g-stats and removes it from the top bar at once (no log-out) | ✓ | ✓ |
| Deletes `~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io/` | ✓ | ✓ |
| Removes g-stats from GNOME's enabled and disabled extension lists | ✓ | ✓ |
| Deletes your configuration, `~/.config/g-stats/` | kept, for a later reinstall | ✓ |

The removal goes through `gnome-extensions uninstall`, as above. Both commands are safe to
run twice, or when g-stats is not installed. Installing it again later is a first install:
`just install`, then one log-out.

Then, optionally:

- delete the `g-stats` folder itself (`rm -r g-stats`), which holds the source and the build
  output (`target/`, `build/`, `extension/node_modules/`);
- remove the build tools if nothing else uses them: Rust with `rustup self uninstall`, the
  Node.js release with `nvm uninstall <version>` (`nvm ls` lists them), and `just` with
  `sudo apt remove just` (keep `git`, `curl` and `build-essential` if you use them).

## Building a zip yourself

`just package` builds the same `g-stats.zip` as a release, in `build/`, with its
`SHA256SUMS` (it needs `zip`: `sudo apt install zip`), and `just package-test` checks it and
installs it in a headless test session. Install it on another machine with the
[release steps](#from-a-release-recommended). The zip contains a native x86_64 binary built
against the build machine's C library: use it on the same distribution release, or build
from source on the target machine.

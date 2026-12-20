# Configuration

g-stats has no settings window. It is configured with one optional text file, written in
[TOML](https://toml.io) (`key = value` lines under `[section]` headers, `#` comments):

```
~/.config/g-stats/config.toml        ($XDG_CONFIG_HOME/g-stats/config.toml if that is set)
```

Without the file, g-stats uses the defaults listed under [Options](#options).

## Changing the configuration

1. **Open the file.** Click the widgets in the top bar and choose **Edit Configuration**: the
   file is created with every option and a comment on each (an existing file is never
   overwritten), then opened in your text editor. From a terminal, `just config-init` creates
   it the same way (without `just`: `mkdir -p ~/.config/g-stats` and copy
   [`config/default.toml`](../config/default.toml) there as `config.toml`), and any editor
   opens it: `gnome-text-editor ~/.config/g-stats/config.toml`.
2. **Change what you want.** Every key is optional: delete the ones you do not change. A file
   with only
   ```toml
   [panel]
   box = "left"
   ```
   is a complete configuration.
3. **Save.** The change applies within about 2 seconds (4 in Power Saver mode). Nothing to
   restart, reload or log out.

### Do I need to restart anything?

| You did | What to do |
| --- | --- |
| Saved `config.toml` | Nothing: applied within about 2 s |
| Saved a file with a mistake | Fix it and save. Meanwhile the dropdown's first line names the line and the problem, and the previous settings stay in effect |
| Deleted `config.toml` | Nothing: back to the defaults within about 2 s |
| Replaced it with another file (an example, a symlink) | Nothing: applied within about 2 s |
| Updated g-stats (`git pull`) | `just install` (no log-out), or without `just` the build and copy, then a log-out ([installation.md](installation.md#updating)). Only the update needs it, not the configuration |

The only case where saving seems to do nothing: an option added by an update while the
session still runs the older code. Finishing the update fixes it (previous row).

### Starting from an example, or from your dotfiles

Ready-made files are in the repository's [`config/`](../config/README.md) directory: the
commented [`default.toml`](../config/default.toml) and [examples](../config/examples). Copy
one into place:

```sh
mkdir -p ~/.config/g-stats
cp config/examples/battery-saver.toml ~/.config/g-stats/config.toml
```

If you keep your configuration in a dotfiles repository, a symbolic link works too, and
edits to the linked file apply like any other save:

```sh
ln -s ~/dotfiles/g-stats/config.toml ~/.config/g-stats/config.toml
```

### Errors and checks

- **Validated:** unknown keys and wrong types are errors, so a typo never goes unnoticed. The
  file is then *not* applied: g-stats keeps its last valid settings (the defaults at
  start-up) and shows one line at the top of the dropdown, such as:
  ```
  Configuration not applied: config.toml, line 3: unknown field `per_cor`, expected one of `per_core`, `merge_smt`, `smoothing`
  ```
  The line disappears as soon as a valid file is saved.
- **Clamped:** numbers out of range (for example `interval_ms = 50`) are set to the nearest
  valid value, with a warning in the log (`just logs`).
- **Saving in several steps is fine:** g-stats checks the file once per refresh and applies
  it only when it has stopped changing.

To check a file from the terminal before using it, run the daemon once with it. Problems
appear first, then the effective configuration as JSON:

```sh
~/.local/share/gnome-shell/extensions/g-stats@ailequal.github.io/bin/g-stats-daemon \
    --config my-config.toml --once
```

(`target/release/g-stats-daemon` in the repository is the same program.)

## Options

The options shape the top bar: what it shows, where, how and how often. The dropdown is the
same for every configuration ([below](#the-dropdown)).

### Top level

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `interval_ms` | integer, 250–10000 | `1000` | How often the data refreshes, in milliseconds. The default matches Stats: network bursts and 1-second CPU spikes show at once. Each refresh redraws part of the top bar, so a higher value uses less CPU: `2000` halves the cost, but smooths spikes away and makes network bursts lag; see [performance.md](performance.md). The slower lookups keep their own pace whatever the value (the default-route check, and the process scan while the dropdown is open, every 3 s). The dropdown's charts show the last 60 refreshes, one minute at the default. |
| `power_saver_interval_ms` | integer, 250–10000, or `0` | `2000` | How often the data refreshes while GNOME's power mode is **Power Saver** (Quick Settings → Power Mode, or Settings → Power). g-stats follows the mode automatically and switches back when it changes. It only ever slows refreshing down: if `interval_ms` is already slower, that is kept. `0` turns this off. Needs power-profiles-daemon, which Ubuntu and most GNOME distributions install; without it, `interval_ms` always applies. |

### `[panel]`: the top bar

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `box` | `"left"`, `"center"`, `"right"` | `"right"` | Which area of the top bar holds g-stats |
| `position` | integer ≥ 0 | `0` | Slot inside that area, counted from its left end; `0` is the first slot. A number past the last slot puts g-stats at the end. |
| `widgets` | list of `"network"`, `"memory"`, `"cpu"`, `"sensors"`, `"battery"` | the first four, in that order | Widgets shown, left to right. Remove an entry to hide it; duplicates are ignored. The dropdown is not affected: it always shows every section. An empty list `[]` shows a small chart icon instead, so the dropdown stays reachable. |
| `style` | `"gnome"`, `"stats"` | `"gnome"` | Look of the top bar widgets (the dropdown is the same in both); both show the same data in the same layout. `"gnome"` matches the top bar's own icons: CPU and RAM icons, frames as tall as the status icons, and up/down arrows that light up with network traffic. `"stats"` looks like Stats on macOS: stacked `RAM`/`CPU` letters, taller frames, and network dots that dim with traffic. See [ui.md](ui.md#top-bar). |

The widgets:

| Widget | Shows |
| --- | --- |
| `network` | Upload (top) and download (bottom) rate, each with an activity marker (see `style`) |
| `memory` | One bar: used memory |
| `cpu` | One bar per core (see `[cpu]`) |
| `sensors` | The CPU temperature (see `[sensors]`) |
| `battery` | Not shown by default. The laptop's power draw on battery (`10.7 W`), the charging power (`+25.0 W`), or `AC` when plugged in and not charging. GNOME's battery icon already shows the level, so this shows what it does not. Hidden on machines without a battery. Updates about every 30 s (UPower's pace). |

### `[network]`

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `interface` | string | `"auto"` | `"auto"` measures the interface that holds the default route and follows it when you switch between Wi-Fi and Ethernet. Otherwise give an interface name from `ip -br link`, such as `"enp3s0"` (Ubuntu names wired interfaces `enp…` and Wi-Fi `wlp…`). A name that does not exist shows the network as offline. |

### `[cpu]`

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `per_core` | boolean | `true` | One bar per core; `false` draws a single bar for the whole CPU |
| `merge_smt` | boolean | `true` | With `per_core`, merge SMT siblings (hyper-threads) into one bar per physical core. `false` draws one bar per logical CPU. |
| `smoothing` | boolean | `true` | Lightly smooth the top bar's CPU bars: they rise quickly (a one-second spike still shows at about 70 % of its height) and fall gently, and a bar keeps its height until the value is clearly past the next pixel. The bars jitter less and redraw less often ([ui.md](ui.md#top-bar)). The dropdown always shows the exact values. `false` shows every reading as is. |

### `[sensors]`

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `source` | `"cpu_average"`, `"cpu_package"` | `"cpu_average"` | Temperature in the top bar: the mean of the per-core sensors, or the package sensor (often a few degrees higher). The dropdown lists both. |
| `unit` | `"celsius"`, `"fahrenheit"` | `"celsius"` | Unit of every temperature, in the top bar and the dropdown |

### The dropdown

The dropdown has no options: it is the same for every configuration, with every section in a
fixed order (CPU, memory, network, sensors, battery) and four grouped rows per process table
([ui.md](ui.md#dropdown)). No option changes its layout or what it shows; it only shares
the top bar's data settings: the refresh interval, `network.interface` and `sensors.unit`. A
`[dropdown]` section is an error, like any unknown key.

## Examples

Seven complete files, from the defaults written out (`vanilla`) to the lowest cost
(`battery-saver`), are in [`config/examples/`](../config/examples); the list of what each is
for, and which example shows which option, is in [config/README.md](../config/README.md).
Copy one with `cp config/examples/<name>.toml ~/.config/g-stats/config.toml`.

Common changes, each a complete file on its own:

**Like the default, but on the left of the top bar, after the existing items:**

```toml
[panel]
box = "left"
position = 10
```

**The look of Stats on macOS (stacked `RAM`/`CPU` letters, network dots):**

```toml
[panel]
style = "stats"
```

**Only CPU and temperature, with one bar for the whole CPU:**

```toml
[panel]
widgets = ["cpu", "sensors"]

[cpu]
per_core = false
```

**Lighter on battery, always: refresh every 2 seconds.** (In GNOME's Power Saver mode,
g-stats already refreshes every 2 seconds without any file; see `power_saver_interval_ms`.)

```toml
interval_ms = 2000
```

**Fahrenheit, package temperature, Ethernet pinned:**

```toml
[sensors]
source = "cpu_package"
unit = "fahrenheit"

[network]
interface = "enp3s0"
```

## Notes for developers

- The reference file is [`config/default.toml`](../config/default.toml). It is embedded in
  the daemon (`--print-default-config`), and a unit test checks that it matches the
  built-in defaults (`Config::default()` in `crates/protocol/src/config.rs`).
- Another test parses every file in `config/examples/`: each must be valid and produce no
  warnings; `vanilla.toml` must equal the defaults and write out every option, and every
  other example must change at least one. Keep the examples in sync when options change.
- The daemon is the only component that reads the file. It sends the effective
  configuration to the extension in a `config` message ([protocol.md](protocol.md)), so both
  always agree ([why](decisions.md#a-toml-file-no-settings-window)).
- Adding an option means updating three places that must agree: the Rust field (with a doc
  comment), `config/default.toml`, and this page. Validate in `Config::clamped`, and prefer
  clamping with a warning over rejecting the file.
- Add an option only for a real need. The defaults are the product; options are escape
  hatches.

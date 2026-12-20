# Configuration files

g-stats reads one optional file, `~/.config/g-stats/config.toml`, written in
[TOML](https://toml.io): `key = value` lines grouped under `[section]` headers, with `#`
comments. Every key is optional, and changes apply as soon as the file is saved. The options
shape the top bar; the dropdown is the same for every file.

| File | What it is |
| --- | --- |
| [`default.toml`](default.toml) | The reference: every option at its default value, each with a full explanation. It is what **Edit Configuration** (in the dropdown) and `just config-init` write when you have no file yet. |
| [`examples/vanilla.toml`](examples/vanilla.toml) | The defaults again, every option written out with a one-line comment, all on one screen: a starting point to edit. Copying it changes nothing. |
| [`examples/minimal.toml`](examples/minimal.toml) | The smallest useful file: one change (g-stats on the left), everything else default |
| [`examples/stats-like.toml`](examples/stats-like.toml) | For people coming from Stats on macOS: Stats' look (`style = "stats"`), with the settings that match a Stats setup spelled out |
| [`examples/compact.toml`](examples/compact.toml) | The narrowest top bar: no network widget, one CPU bar, package temperature |
| [`examples/power-user.toml`](examples/power-user.toml) | The most detail: battery watts in the top bar, one bar per logical CPU, unsmoothed, package temperature |
| [`examples/battery-saver.toml`](examples/battery-saver.toml) | The lowest cost, always: 2 s refresh (4 s in Power Saver mode), memory and CPU only |
| [`examples/desktop-ethernet.toml`](examples/desktop-ethernet.toml) | A desktop on a cable: the wired interface pinned by name (replace `enp3s0` with yours), no slowdown in Power Saver mode, next to the clock, Fahrenheit |

To use an example, copy it into place, replacing any file you already have:

```sh
mkdir -p ~/.config/g-stats
cp config/examples/battery-saver.toml ~/.config/g-stats/config.toml
```

It applies within about 2 seconds; nothing needs restarting. To go back to the defaults,
delete the file. More in [docs/configuration.md](../docs/configuration.md#changing-the-configuration).

Every option is documented in [docs/configuration.md](../docs/configuration.md). Each example
starts with what it is for and the command to copy it. Unit tests keep the examples valid
and in step with the options ([details](../docs/configuration.md#notes-for-developers)).

### Every option, shown by at least one example

Together, the examples change every option from its default and use every value of each
choice; `default.toml` and `vanilla.toml` show the defaults themselves. A unit test
(`examples_together_show_every_option_and_value`) fails if a new option or value is not shown
by any example.

| Option | Default | Shown by |
| --- | --- | --- |
| `interval_ms` | `1000` | `2000`: battery-saver |
| `power_saver_interval_ms` | `2000` | `4000`: battery-saver; `0` (off): desktop-ethernet |
| `panel.box` | `"right"` | `"left"`: minimal; `"center"`: desktop-ethernet; `"right"` spelled out: stats-like |
| `panel.position` | `0` | `1`: desktop-ethernet |
| `panel.widgets` | network, memory, cpu, sensors | adds `battery`: power-user; fewer: compact, battery-saver |
| `panel.style` | `"gnome"` | `"stats"`: stats-like |
| `network.interface` | `"auto"` | `"enp3s0"`: desktop-ethernet |
| `cpu.per_core` | `true` | `false`: compact |
| `cpu.merge_smt` | `true` | `false`: power-user |
| `cpu.smoothing` | `true` | `false`: power-user |
| `sensors.source` | `"cpu_average"` | `"cpu_package"`: compact, power-user |
| `sensors.unit` | `"celsius"` | `"fahrenheit"`: desktop-ethernet |

## Edge cases (`tests/`)

[`tests/`](tests) holds files that exist to test g-stats, not to be used:

| File | Expected result |
| --- | --- |
| [`tests/empty-widgets.toml`](tests/empty-widgets.toml) | No widgets: a small chart icon keeps the dropdown reachable |
| [`tests/invalid-key.toml`](tests/invalid-key.toml) | A typo: rejected with its line number; g-stats runs on its previous settings and shows the error in the dropdown |
| [`tests/fastest.toml`](tests/fastest.toml) | The minimum interval (250 ms): smooth, no warning |
| [`tests/left-reordered.toml`](tests/left-reordered.toml) | Left box, reversed widget order, Fahrenheit in the top bar and the dropdown |

A unit test checks what each file must parse to, and fails if a file is added without
expectations. `just smoke-configs` loads each file in a headless GNOME Shell and saves
screenshots (`just smoke-configs examples` or `all` to include the examples).

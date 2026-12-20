# Performance

g-stats must cost less than the problems it helps you spot. These are the budgets, the rules
that keep them, and the measurements. The measurements were taken on the reference machine,
a ThinkPad with a mid-range Intel CPU (4 cores, 8 threads), with the default configuration.
Absolute numbers vary between machines; the comparisons between variants are what matter.

## In short

With the default configuration, on the reference machine:

| | CPU (share of one core) | Memory |
| --- | --- | --- |
| Daemon, dropdown closed | ~0.1 % | ~3 MB resident |
| Drawing in gnome-shell, dropdown closed | ~0.6 % | — |
| **Total, dropdown closed** | **~0.7 %** | |
| Total while the dropdown is open | ~1.5–2 % (process scan and charts) | |
| In Power Saver mode | about half of the closed figure | |

Nothing runs while the screen is locked: the daemon is stopped.

## Budgets

| Metric | Budget (dropdown closed) | Budget (dropdown open) |
| --- | --- | --- |
| Daemon CPU time | < 0.2 % of one core at 1 s interval | < 1 % of one core |
| Daemon resident memory | < 5 MB | < 8 MB |
| Process scan | — | every 3 s, never while closed |
| Daemon binary size | < 1.5 MB | — |
| Work in gnome-shell per tick | one `JSON.parse` of < 1 KB, only labels that changed, one redraw per changed chart | the same plus the dropdown's rows |
| Wake-ups | one per interval (plus one `stat()` of the config file) | the same |

## Rules

**Daemon**

- One thread, blocking `poll()` on stdin with a timeout. No async runtime and no busy loops.
- Buffers are allocated once and reused: file reads go into the same `String` every tick,
  and JSON goes into the same `Vec<u8>`.
- Hot files are read every tick, detail files only while the dropdown is open, and discovery
  (topology, hwmon) only at start-up or when something changes.
- Never read `/proc/<pid>/smaps_rollup`; `statm` gives resident and shared pages at a
  fraction of the cost.
- Read files with plain `read(2)` calls (`root::read_path_into`). `std::fs::read_to_string`
  first queries the file size (`statx` + `lseek`), which is useless for `/proc` and `/sys`
  (they report 0) and doubled the system calls of a process scan. Reading into a buffer's
  spare capacity also avoids zero-filling 4 KB per file.
- Reuse path buffers in loops over processes instead of formatting a new path per file.
- Release builds use fat LTO, `codegen-units = 1`, `panic = "abort"`, and are stripped.
- In GNOME's Power Saver mode, ticks slow down to `power_saver_interval_ms` (2 s by
  default), halving the work of both processes exactly when power matters. The extension
  follows the mode through D-Bus signals, so watching it costs nothing between changes.

**Extension**

- No file I/O and no `/proc` parsing in gnome-shell; the data comes from the daemon, except
  the power mode and the battery, which come as D-Bus signals from the services GNOME
  already runs (no polling). The battery is deliberately not read from sysfs: a fresh
  reading costs ~2.5 ms of CPU on the reference ThinkPad
  ([data-sources.md](data-sources.md#battery)).
- Update an actor only when its displayed value actually changed.
- Top bar charts are a handful of plain actors (a frame and one small widget per bar) that
  are moved and resized in place, and only when a bar changes by at least one device pixel.
  They are **not** `St.DrawingArea`s: in GNOME Shell 50, `queue_repaint()` re-renders the
  Cairo surface and uploads it as a texture right away, which measured ~0.3 ms per update.
  Network markers (arrows or dots) change through the actor's `opacity`, which needs no
  re-render at all.
  Cairo stays the right tool for the dropdown's history charts, which are only drawn while
  the dropdown is open.
- Colors are applied as inline styles only when the theme changes (`style-changed`), never
  per tick.
- Fixed-width numbers so the panel never needs a new layout pass because of a value.
- CPU bars are lightly smoothed with pixel hysteresis (`cpu.smoothing`), so small
  fluctuations do not move a bar, and with it trigger a redraw, every tick.
- Dropdown content is only updated while the dropdown is open. While closed, a sample only
  appends three numbers to the chart histories.
- The dropdown's history charts stay Cairo drawings: they are redrawn only while the dropdown
  is open, about 0.5 % of one core in total while it is visible. Rewriting them as actors,
  like the top bar charts, is a possible later optimization.

## How to measure

### The daemon

`ps` and `/proc/<pid>/stat` count CPU time in 10 ms ticks, too coarse for the daemon.
Use the nanosecond counter in `/proc/<pid>/schedstat` instead:

```sh
just build-daemon
(sleep 31) | target/release/g-stats-daemon > /dev/null &
sleep 0.3; pid=$(pgrep -n -f target/release/g-stats-daemon)
a=$(cut -d' ' -f1 /proc/$pid/schedstat); sleep 30; b=$(cut -d' ' -f1 /proc/$pid/schedstat)
echo "on-CPU: $(( (b - a) / 1000 )) us in 30 s"; grep VmRSS /proc/$pid/status
```

### The extension inside gnome-shell

```sh
just measure          # 4 runs × 30 s per variant, takes about 8 minutes
```

`scripts/measure-shell-cost.sh` starts isolated headless shells (Ubuntu mode, rendering on the
real GPU through the DRM render node), alternately with and without g-stats. After a 20 s
warm-up it reads gnome-shell's on-CPU time over the window, and reports the difference of the
medians. A freshly started shell has bursts of start-up work, so individual runs vary a lot;
trust the medians, and rerun on an idle machine for small differences.

To see where time goes inside the extension, temporarily wrap `DaemonClient.dispatch` with
`GLib.get_monotonic_time()` and log averages. That is how the `St.DrawingArea` cost above was
found: JSON parsing took ~45 µs per message, setting a label's text ~50 µs, and a drawing
area's `queue_repaint()` ~280 µs.

## Measurements

Taken on the reference machine from 2026-12-17 to 2026-12-19, with the default configuration unless stated otherwise. The
gnome-shell figures are medians of 3–4 headless runs per variant (`just measure`, with
`G_STATS_MEASURE_CONFIG` for the partial variants) on a machine that was otherwise busy
(20–40 % I/O wait), so small differences are within noise.

### What g-stats costs

| Scenario | Result |
| --- | --- |
| Daemon binary size (release build) | 836 KB |
| Daemon alone, dropdown closed | 0.78 ms of CPU per second = **0.08 %** of one core; **2.9 MB** resident |
| Daemon alone, dropdown open (process scan every 3 s) | 9.1 ms/s = **0.9 %** of one core |
| Extra gnome-shell CPU, default widgets | **+0.5–0.6 %** of one core (+160 to +192 ms per 30 s over several sessions) |
| Extra gnome-shell CPU, `widgets = []` (data flow only, nothing drawn) | +0.07 % (within noise) |
| Extra gnome-shell CPU, `widgets = ["cpu"]` | +0.19 % |
| `style = "gnome"` against `style = "stats"`, same session | +0.64 % against +0.62 %: the same within noise |
| Refreshing every 2 s (Power Saver mode, or `interval_ms = 2000`) against 1 s | gnome-shell +0.30 % against +0.63 %; daemon 14–16 against 22–30 ms per 30 s: both halve |
| Extension work per tick (parse and update), dropdown closed | Median 1.1 ms |
| Extension work per tick, dropdown open | Median 5.5 ms (network 1.8, CPU 1.1, process tables 0.7, sensors 0.5, memory 0.1 ms), mostly the two history charts; irregular peaks of 11–16 ms, probably garbage collection. The dropdown is open briefly and does not animate |

### Design choices and the measurements behind them

| Choice | Measured alternative | Result |
| --- | --- | --- |
| Top bar charts made of plain actors, not `St.DrawingArea` | The same charts drawn with Cairo | Extension work per tick ~2.7 ms with Cairo, ~0.95 ms with actors |
| Plain `read(2)` calls and reused path buffers in the process scan | `std::fs::read_to_string` (open, statx, lseek, two reads, close per file) | With a scan every tick: 33.5 ms/s with `read_to_string`, 22.7 ms/s with plain reads |
| A process scan every 3 s while the dropdown is open | Every tick, every 2 s | 22.7 ms/s every tick, 11.3 every 2 s, 9.1 every 3 s |
| Smoothed CPU bars (`cpu.smoothing`) | Raw values | Ticks that move a bar: 69 % against 97 % (trace replay, [ui.md](ui.md#top-bar)). The CPU difference was within the noise of a busy machine (+0.47 % on, +0.82 % off); rerun `just measure` on an idle machine to quantify it |
| Battery from UPower, not sysfs | Reading `/sys/class/power_supply` in the daemon | ~2.5 ms of CPU per fresh sysfs reading; nothing extra with UPower ([data-sources.md](data-sources.md#battery)) |

**Reading these numbers.**

- Moving the data costs almost nothing in the shell: spawning, parsing one JSON line per
  second and keeping the daemon running add +0.07 %.
- Nearly all of the cost is gnome-shell **laying out and rendering a new frame** because
  something in the top bar changed. Without g-stats a quiet desktop renders almost no frames;
  with it, one frame per second.
- The cost grows with what changes: bars that move cost less than text that changes every
  second (the two network rates), because new text needs text layout and glyph rendering.
- This is inherent to any once-per-second visible update. The levers are the ones above:
  change nothing that does not visibly change, and let users choose `interval_ms = 2000`,
  which halves the cost.

The daemon's own per-tick cost is mostly the kernel generating `/proc/stat`, whose `intr` line
lists hundreds of interrupt counters. If that ever matters, read only the first lines of the
file.

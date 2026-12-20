# UI specification

The reference is the author's macOS [Stats](https://github.com/exelban/stats) setup
(`Stats.plist`, v3.1.4), adapted to GNOME conventions. The aim is the most useful
information at a glance, plus a little more on click, and no more than that.

**Units.** Sizes and rates use decimal units, written `KB`, `MB` and `GB` (1 KB = 1000
bytes), as GNOME Files and System Monitor do, so the values match GNOME's own apps. Rates
under 1 MB/s are shown in whole KB/s, as in Stats; larger values keep one decimal below 10
units (`1.2 MB/s`, `15 GB`).

## Top bar

One button (a `PanelMenu.Button`) holds every widget. Default order, left to right, in the
two looks set by `panel.style`:

```
 "gnome" (default)                         "stats"

 ↑   2 KB/s  ▤ ┌─┐  ▣ ┌──────┐  46°         •   2 KB/s  R ┌─┐   C ┌──────┐   46°
 ↓ 340 KB/s    └─┘    └──────┘             • 340 KB/s  A │█│   P │▆▃▇▂  │
                                                       M └─┘   U └──────┘
 network     memory  cpu         sensors    network    memory  cpu          sensors
```

Both show the same data in the same order, and only the top bar changes: the dropdown is
the same in both. "stats" reproduces the reference setup; "gnome"
adapts it to the GNOME top bar, whose items are 16 px symbolic icons and short labels:

| | `"gnome"` | `"stats"` |
| --- | --- | --- |
| Memory and CPU label | Bundled symbolic icon (memory module, chip) at the status-icon size, `1.091em` of the panel font (16 px at 100 %) | Stacked letters `R A M` / `C P U` in 6 pt |
| Chart frame height | Same as the status icons, centered | Panel height minus 5 px at the top and bottom |
| Network marker | Up and down arrows (10 px symbolic icons): 40 % opacity while idle, full while that direction moves at least 1 KiB/s | 6 px dots: full text color while idle, dimmed while active (Stats' greys: 57 % upload, 44 % download) |

Why "gnome" is the default: the stacked 6 pt letters are the least legible part of the bar
and have no equivalent in GNOME; a tall frame filled from the bottom looks like the battery
icon next to it; and arrows say which row is upload without relying on Stats' convention.
The icons are bundled (`extension/icons/`, drawn on the pixel grid) because neither Adwaita
nor Yaru has separate CPU and memory icons; their `-symbolic.svg` names make the shell
recolor them to the panel text color.

| Widget | Stats equivalent | Rendering |
| --- | --- | --- |
| `network` | `speed`, two rows, dots, monochrome | Two rows in 9 pt: upload on top, download below, values right-aligned in a fixed-width column. An activity marker (arrow or dot, see above) on the left of each row. Values use `formatRate` (`0 KB/s`, `340 KB/s`, `1.2 MB/s`). |
| `memory` | `bar_chart`, label + frame, monochrome | Label (see above), then a 10 px wide frame (1 device-pixel line, 2 px corner radius) holding one bar filled to `used / total`. |
| `cpu` | `bar_chart`, per core, label + frame, monochrome | Label, then a frame holding one bar per physical core (per logical CPU with `cpu.merge_smt = false`). The frame width grows with the bar count, close to Stats' steps (4 bars → 30 px, 8 → 40 px, 12 → 50 px …) but adjusted by a few pixels so that every bar is equally wide: at 100 %, 31 px for 4 bars and 43 px for 8. |
| `sensors` | `sensors`, "Average CPU" | One value in the regular panel font: `46°`, with no unit letter (the dropdown spells it out). A dash (`–°`) when the machine has no supported sensor. |
| `battery` (optional) | `battery`, off in the reference setup | The power draw on battery, `10.7 W`; `+25.0 W` while charging; `AC` when plugged in and not charging (charge thresholds) or full. Watts are right-aligned in a minimum width that fits `10.7 W`, so a changing reading never shifts the top bar; `AC` takes only its own width. Hidden without a battery. Not in the default list: GNOME's own battery icon shows the level, and the watts matter mostly to people who look for them. |

Measurements: frames are as tall as the status icons ("gnome") or inset 5 px from the top
and bottom of the panel button ("stats"); widgets are 18 px apart; bars sit one device pixel
inside the frame, with 1 device pixel between bars. Every bar has the same whole number of
device pixels and every edge is snapped to whole device pixels, so at 100 % and 200 % the
bars are crisp and equal (checked headless: `G_STATS_SMOKE_SCALE`, see
[development.md](development.md#smoke-test-and-screenshots)). At fractional scales (125 %,
150 %) GNOME Shell places the whole chart, frame included, between device pixels, so it
looks slightly soft and neighbouring bars can differ by a pixel; that placement is the
shell's, before g-stats draws anything.

GNOME rules the widgets follow:

- **Colors:** text, bars and frames use the panel's foreground color (bars fully opaque,
  frames semi-transparent), so light and dark panels work without theme-specific CSS. This
  matches the monochrome style of the Stats setup.
- **No jitter:** digits use tabular figures (`font-feature-settings: "tnum"`), and each value
  label has a minimum width matching its longest normal value, so the panel never re-flows
  as numbers change.
- **Behavior:** the button uses the standard panel button hover and active states and is
  keyboard accessible, like every other top bar item.
- **Height:** "gnome" charts and icons are exactly as tall as the shell's status icons, so
  they line up with Wi-Fi, volume and battery. "stats" charts fill the panel height minus the
  standard vertical padding, and the three-letter vertical labels use a tiny font (about
  7 px, as in Stats).
- **Steady CPU bars** (`cpu.smoothing`, on by default): raw per-core usage moves a few
  percent every second, so without smoothing nearly every tick would move some bar by a
  pixel. Each bar moves towards the new value by 70 % of the gap per second when rising and
  50 % when falling (time constants, so 1 s and 2 s refreshes look alike), and keeps its
  pixel height until the value is more than 0.25 px past the rounding boundary
  (`ui/smoothing.ts`). Replaying a recorded 5-minute trace of the reference machine (4 bars,
  38 % average load), with the "gnome" 12 px bars: ticks that move any bar, 69 % with
  smoothing against 97 % without; bar motion, 1.7 against 4.6 px per tick. With the taller
  "stats" bars: 87 % against 99 %, and 3.1 against 6.7 px. A
  sustained load is shown fully within 3 s, and a one-second spike at 72 % of its height.
  Stats itself does not smooth; it only skips redraws for changes under 1 %, which g-stats
  does per pixel. The memory bar, the dropdown's numbers and its CPU chart use raw values.
- **Drawing:** a chart is a frame actor (CSS border) holding one small actor per bar, moved
  and resized only when a bar changes by at least one device pixel. Labels are only updated
  when their text changes. Colors come from the panel's foreground color (see
  [performance.md](performance.md) for why these are not Cairo drawings).
- **State:** while the daemon restarts, the widgets are dimmed (stale data). If it stops for
  good, a ⚠ appears after them and the dropdown explains why.

## Dropdown

Clicking the button opens one dropdown with a section per module
([why](decisions.md#one-button-one-dropdown)). **It is the same for every
configuration:** the configuration file only shapes the top bar, so the dropdown always shows
every section, in the same order, with the same rows. Each section has a bold title with a
headline value on the right, then label/value rows (labels dimmed), and at most one small
chart.

The order follows what people open it for: what is using the CPU and the memory first (their
two process tables end up next to each other), then the network, the sensors, and the battery.

| Section | Headline | Rows |
| --- | --- | --- |
| **CPU** | Usage % | User / system / I/O wait · history chart · Frequency · Load average · Uptime · Top processes by CPU |
| **Memory** | Used % | Used (`12 GB of 24 GB`) · Swap (`None` without swap) · Pressure (`Normal`, `Moderate · 4%`, `High · 23%`) · Top processes by memory |
| **Network** | Interface (`wlp2s0`), or `Offline` | Upload / download (`2 KB/s / 340 KB/s`) · history chart (upload above the line, download below, scale in the caption) · IPv4 address · IPv6 address (`None` without a global one) · Wi-Fi signal (`-50 dBm · Excellent`; `–` when not on Wi-Fi) · Sent / received since the interface came up |
| **Sensors** | — | CPU package, CPU cores (average), each SSD (NVMe, and SATA with `drivetemp`), Wi-Fi card (`44 °C`, unit spelled out), fans (`2400 RPM`; `0 RPM` when a laptop fan stands still; a desktop motherboard's empty fan headers are left out). The list depends on the machine and is rebuilt each time the dropdown opens; `No supported sensors` when there are none |
| **Battery** | Level % | Power (`10.7 W from battery`, `Charging at 25.0 W`, `Plugged in, not charging`, `Plugged in, fully charged`) · Time (`2 h 36 min left`, `1 h 5 min until full`, as UPower estimates them, the same figures GNOME shows) · Health (`80% · 45.7 of 57.0 Wh`: capacity when full now against when new; all batteries combined) · Charge cycles (`313`, or `313 · 120` with two batteries). Only on machines with a battery |
| **Footer** | | **System Monitor** (GNOME System Monitor, or Resources, which Ubuntu 26.04 installs instead; hidden if neither is installed) · **Edit Configuration** (creates `config.toml` with the documented defaults if missing, then opens it in the default editor) |

Rows never appear or disappear while the dropdown is open: a value that does not apply shows
`None` or `–`, so plugging in the charger or switching from Wi-Fi to Ethernet does not make
the layout jump. Only the machine decides what exists (a battery, the sensor list).

History charts hold the last 60 samples: one minute at the default `interval_ms`. Their caption
says which span they cover (`Last minute`, `Last 2 minutes`), from the interval in effect, so
it also follows power saver (see `power_saver_interval_ms`). The top bar shows nothing about
power saver: the only visible difference is the slower refresh, which is the point.

Process tables list the top four entries, grouped by name: a grouped row shows the number of
processes (`chrome ×54`). CPU shares are of the whole machine, with one decimal below 10 %;
memory is resident minus shared, like GNOME System Monitor. The CPU table says "Measuring…"
for about a second after opening, while the first scan sets its baseline.

**Size.** With every section, battery included, the dropdown is 1023 px tall at 100 %
(measured headless with Ubuntu's font), so it fits a 1080p screen without scrolling. That is
why the process tables have four rows and upload and download share one row. On smaller
screens the sections scroll (GNOME caps a top bar menu at the work area height) and the footer
buttons stay visible below them; the overlay scrollbar runs in the right margin, not over
the values. Checked headless on a 1366×768 screen and at 200 % scaling (960×540 logical
pixels). The dropdown keeps its width while open: no row's text grows past it.

A status line at the top appears only when there is something to report: a broken
configuration file, a data collector that is restarting or has stopped, or a file that could
not be opened.

**Light and dark style.** Nothing has a fixed color: the top bar's text, bars, frames and
icons and the dropdown's text and charts take the theme's foreground color (secondary text
is dimmed with opacity), and follow a style change at once (`style-changed`). Checked
headless in both of Ubuntu's styles (`G_STATS_SMOKE_SCHEME`, see
[development.md](development.md#smoke-test-and-screenshots)): dark text on the light
dropdown, light text on the dark one; the top bar is dark in both, as in Ubuntu.

**Laptops and desktops.** On a machine without a battery the Battery section and the
`battery` widget do not appear, and on Ethernet the Wi-Fi signal row shows `–`. A desktop's
extra sensors (more fans, SATA SSDs) replace the Battery section's height, so the dropdown
still fits a 1080p screen in typical setups, and scrolls otherwise.

## Deliberately left out

These Stats features are not planned, so the UI stays small:

- GPU monitoring (untestable across drivers: [why](decisions.md#no-gpu-monitoring));
- per-process network traffic (needs root or eBPF on Linux);
- "available memory" (it is total minus used, already shown);
- Bluetooth, clock, remote monitoring, fan control;
- desktop widgets and notifications;
- public IP address (needs a request to an external service).

A disk module is off in the reference setup and not included; it is a possible later
addition ([ideas for later](development.md#ideas-for-later)). The battery, also off there, is included because GNOME
shows no watts: an optional widget and a dropdown section, both from UPower.

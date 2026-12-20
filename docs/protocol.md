# Daemon protocol

The extension and the daemon talk over the daemon's stdin and stdout. Each message is a
single JSON object terminated by `\n`. stderr is free-form diagnostics; it is inherited from
gnome-shell, so it ends up in the journal.

The Rust types in `crates/protocol/src/messages.rs` are the specification. The TypeScript
types are generated from them (`extension/src/generated/`). This document explains them.

## Versioning

`hello.protocol` carries `PROTOCOL_VERSION` (currently **1**). It changes only on
incompatible changes: a removed or renamed field, or a changed meaning. Adding a field or a
message type is compatible, and readers must ignore what they do not know. The extension
refuses a daemon with a different protocol version and reports it in the dropdown.

## Daemon → extension (stdout)

### `hello`

The first message after start-up.

```json
{"type":"hello","protocol":1,"version":"1.0.0"}
```

### `config`

The effective configuration, sent after `hello` and after every successful reload of
`config.toml` (at start-up: `hello`, `config`, `interval`, then one `sample` per tick). The
shape is described in [configuration.md](configuration.md). `warnings` lists values that
were clamped.

```json
{"type":"config","config":{"interval_ms":1000,"panel":{"box":"right","position":0,"widgets":["network","memory","cpu","sensors"]},"...":"..."},"warnings":[]}
```

### `sample`

One per tick. A section is `null` when its module is not read this tick (its widget is hidden
and the dropdown is closed) or has no data yet. Rates need two readings, so the first sample
has `"cpu": null` and `"network": null`.

```json
{"type":"sample","seq":1,
 "cpu":{"usage":0.30,"user":0.20,"system":0.11,"iowait":0.41,"cores":[0.24,0.21,0.26,0.51]},
 "memory":{"total":24392011776,"used":14831849472,"available":9560162304,"swap_total":8589930496,"swap_used":1252782080},
 "network":{"interface":"wlp2s0","rx_rate":22088,"tx_rate":52019},
 "sensors":{"cpu_temp":72.5}}
```

(Shown on several lines for readability; on the wire it is one line.)

| Field | Type | Meaning |
| --- | --- | --- |
| `seq` | number | Tick counter, starting at 0 |
| `cpu.usage` | 0–1 | Busy time over total time, all CPUs |
| `cpu.user` | 0–1 | User + nice |
| `cpu.system` | 0–1 | System + IRQ + soft IRQ |
| `cpu.iowait` | 0–1 | Idle while waiting for I/O (not counted in `usage`) |
| `cpu.cores` | 0–1 each | One value per bar, ordered by lowest CPU id |
| `memory.total`, `.used`, `.available` | bytes | `used = total - available` |
| `memory.swap_total`, `.swap_used` | bytes | |
| `network.interface` | string \| null | Monitored interface; `null` when offline |
| `network.rx_rate`, `.tx_rate` | bytes/s | Received / transmitted, over the measured time since the previous reading |
| `sensors.cpu_temp` | °C \| null | The temperature chosen by `sensors.source`; `null` without a supported sensor |

Byte values are integers. They are exact as JSON numbers up to 2^53 (8 PiB).

#### `detail` (only while the dropdown is open)

`null` unless detail mode is on (see `set_detail`). It holds everything only the dropdown
shows:

```json
"detail":{
 "cpu":{"frequency_mhz":899,"load":[4.47,2.81,3.87],"uptime_s":33453},
 "memory":{"pressure":0.0},
 "network":{"ipv4":"192.0.2.20","ipv6":null,"signal_dbm":-50,"rx_total":8476373799,"tx_total":266127457},
 "sensors":[{"label":"CPU package","kind":"temperature","value":56.0},
            {"label":"SSD nvme0","kind":"temperature","value":44.9},
            {"label":"Fan","kind":"fan","value":4084.0}],
 "processes":{"by_cpu":[{"pid":4711,"name":"chrome","count":56,"cpu":0.301,"memory":5740000000}],
              "by_memory":[ ... ]}}
```

| Field | Meaning |
| --- | --- |
| `cpu.frequency_mhz` | Mean current frequency over all CPUs |
| `cpu.load` | Load average over 1, 5 and 15 minutes |
| `cpu.uptime_s` | Seconds since boot |
| `memory.pressure` | PSI `some avg10`: percent of the last 10 s in which some task waited for memory |
| `network.ipv4`, `.ipv6` | First IPv4 and first global IPv6 address of the monitored interface |
| `network.signal_dbm` | Wi-Fi signal level; `null` on wired interfaces |
| `network.rx_total`, `.tx_total` | Bytes since the interface came up |
| `sensors[]` | `label`, `kind` (`temperature` in °C or `fan` in RPM), `value` |
| `processes` | `null` until the first scan. `by_cpu` is empty for the first scan. The top four of each, grouped by name. Each row: `pid` (for a group, its busiest member), `name`, `count` (processes merged), `cpu` (share of the whole machine, 0–1), `memory` (bytes, resident minus shared) |

The process lists are refreshed every 3 s and repeated on the ticks in between. Only the second reading after opening comes 1 s after the first, since the
first only sets the baseline.

### `config_file`

Reply to `ensure_config_file`: the configuration file exists at `path`.

```json
{"type":"config_file","path":"/home/me/.config/g-stats/config.toml"}
```

### `interval`

The refresh interval in effect. Sent once after the first `config` at start-up, then only
when it changes: after a reload that changes `interval_ms` or `power_saver_interval_ms`, or
when `set_power_saver` switches between the normal and the power saver interval.
`power_saver` tells whether the power saver interval is the one in effect (it is not when
`power_saver_interval_ms` is `0` or no slower than `interval_ms`). The extension uses it for
the dropdown's chart captions ("Last 2 minutes").

```json
{"type":"interval","interval_ms":2000,"power_saver":true}
```

Each change is also logged to stderr, so it shows in `just logs`:
`g-stats-daemon: refreshing every 2000 ms (power saver)`.

### `error`

A non-fatal problem worth showing to the user, for example a broken `config.toml`. The
previous configuration stays in effect.

```json
{"type":"error","message":"Configuration not applied: /home/me/.config/g-stats/config.toml: TOML parse error at line 3 ..."}
```

## Extension → daemon (stdin)

### `set_detail`

Turns detail mode on while the dropdown is open and off when it closes. Detail mode enables
the readers that only the dropdown needs, such as the top processes. When the value changes,
the daemon ticks once immediately so the dropdown fills in without waiting a full interval.

```json
{"type":"set_detail","enabled":true}
```

### `ensure_config_file`

Sent by the dropdown's **Edit Configuration** button. If the configuration file does not
exist, the daemon writes the documented default (`config/default.toml`), creating missing
directories. It never overwrites: the file is created with `O_EXCL`. It then replies with
`config_file`, or with `error` if the file could not be created.

```json
{"type":"ensure_config_file"}
```

### `set_power_saver`

Sent when GNOME's power mode enters (`true`) or leaves (`false`) "Power Saver". The daemon
switches to `power_saver_interval_ms` and back, and announces the result with `interval`.
The new interval counts from the last tick, so leaving power saver refreshes sooner instead
of finishing the long wait. A repeated value changes nothing. The daemon starts with power
saver off; the extension sends the current state after every `hello`, so a restarted daemon
picks it up (it also resends `set_detail` if the dropdown is open).

```json
{"type":"set_power_saver","enabled":true}
```

Invalid lines are logged to stderr and ignored.

## Timing rules

- Ticks follow a fixed schedule: `interval_ms`, or `power_saver_interval_ms` in power saver
  (the `interval` message says which). If the daemon falls behind, for example
  after a stall, it restarts the schedule from the current time instead of sending a burst of
  catch-up ticks.
- A rate needs a measurement window of at least 200 ms. An extra tick that comes sooner (the
  immediate tick after `set_detail`) repeats the previous rate values instead of reporting
  noise.

## Trying it by hand

```sh
just run-daemon            # pretty-printed stream; type commands on stdin
just sample                # one complete sample, then exit
echo '{"type":"set_detail","enabled":true}' | target/release/g-stats-daemon
```

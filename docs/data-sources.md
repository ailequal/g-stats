# Data sources

Where each value comes from on Linux, how it is computed, and its cost. Everything here can
be read without root. "Hot" files are read on every tick; "detail" files only while the
dropdown is open.

## CPU

| Value | Source | Notes |
| --- | --- | --- |
| Usage, user/system/iowait | `/proc/stat` (`cpu` line) | Delta of cumulative tick counters between two reads. `busy = user+nice+system+irq+softirq+steal`, `total = busy+idle+iowait`. `guest` fields are ignored because `user` already includes them. Hot. |
| Per-core bars | `/proc/stat` (`cpuN` lines) | Same computation per CPU. Hot. |
| SMT grouping | `/sys/devices/system/cpu/cpuN/topology/thread_siblings_list` | Read once, and again only if the set of online CPUs changes. **Siblings are often not adjacent ids on Linux**: on a 4-core/8-thread Intel CPU `cpu0` pairs with `cpu4`. Stats' "merge neighbours" logic would be wrong here. A merged bar sums the siblings' deltas before dividing. |
| Frequency | `/sys/devices/system/cpu/cpuN/cpufreq/scaling_cur_freq` | Detail. Mean over CPUs, kHz in the file. |
| Load average | `/proc/loadavg` | Detail. |
| Uptime | `/proc/uptime` | Detail. |

Counters can go backwards (CPU hot-plug), so deltas use saturating subtraction. Offline CPUs
are simply absent from `/proc/stat`.

## Memory

| Value | Source | Notes |
| --- | --- | --- |
| Used | `/proc/meminfo` | `MemTotal - MemAvailable`, the same definition GNOME System Monitor and `free(1)` use. On kernels before 3.14 (no `MemAvailable`), `MemFree + Buffers + Cached` stands in. Values are KiB in the file. Hot. |
| Available, total | `/proc/meminfo` | Hot. |
| Swap | `/proc/meminfo` | `SwapTotal - SwapFree`. |
| Pressure | `/proc/pressure/memory` | `some avg10`: percent of the last 10 s in which at least one task waited for memory (`Documentation/accounting/psi.rst`). Detail. |

## Network

| Value | Source | Notes |
| --- | --- | --- |
| Interface (auto) | `/proc/net/route`, then `/proc/net/ipv6_route` | The interface of the IPv4 default route (destination and mask `00000000`, `RTF_UP` set, `RTF_REJECT` clear) with the lowest metric; if there is none, the IPv6 default route (`::/0`, not `lo`). Re-checked every 3 s, so switching Wi-Fi ↔ Ethernet is followed. |
| Rates | `/proc/net/dev` | Delta of rx/tx bytes over the *measured* time between readings, not the nominal interval. The line is split at the colon, because long names run into the first counter (`br-a9b9104dac89:1448981`). Hot. |
| Local IP | `getifaddrs(3)` (through the `if-addrs` crate) | First IPv4 and first global IPv6 address; link-local `fe80::/10` is skipped. Detail. |
| Wi-Fi signal | `/proc/net/wireless` | Signal level in dBm; drivers that report an unsigned byte (`207.`) are converted (−49). Detail. |
| Totals | `/proc/net/dev` | The cumulative counters themselves: bytes since the interface came up. Detail. |

Following the default route needs no interface-name heuristics: Docker bridges, `veth*`
pairs and Tailscale never hold the default route unless traffic really goes through them. If
a full-tunnel VPN holds the default route, its interface is the one measured, which is the
traffic that leaves the machine. Without a default route (offline) the sample reports
`interface: null` and zero rates. A pinned interface (`network.interface = "enp3s0"`) that
disappears is looked up again on the next tick. When counters go backwards (the interface was
re-created), that tick reports 0 and a new baseline is taken.

## Sensors

Discovered at start-up by scanning `/sys/class/hwmon/hwmon*/name`. The `hwmonN` numbers are
not stable across boots, so sensors are always found by driver name and channel label. If a
read fails (driver reloaded, numbers moved), discovery runs again at once. If no sensor was
found, it retries every 30 s.

| Value | Driver (`name`) | Files |
| --- | --- | --- |
| CPU package / cores | `coretemp` (Intel), `k10temp` / `zenpower` (AMD) | `temp*_input` + `temp*_label`. Package: `Package id N` (Intel), `Tdie`, else `Tctl` (AMD; `Tctl` can include an offset). Per-core: `Core N` (Intel), `Tccd1`… (AMD, per chiplet). `cpu_average` is the mean of the per-core sensors, falling back to the package if there are none; `cpu_package` is the hottest package. Kernel docs: `Documentation/hwmon/{coretemp,k10temp,sysfs-interface}.rst`. |
| NVMe drives | `nvme` | `temp1_input` (`Composite`) |
| SATA SSDs | `drivetemp` (only when that module is loaded) | `temp1_input`; the drive is named from its block device (`SSD sda`); hard disks (`queue/rotational` = 1) are left out |
| Wi-Fi card | `iwlwifi_1` | `temp1_input` |
| Fans | any hwmon driver except GPU drivers | `fan*_input` (RPM). A device with one or two fans (a laptop) lists them always, `0 RPM` when they stand still; a bank of three or more (a desktop motherboard) lists those that spin or have a `fan*_label`. Several unlabeled fans are numbered `Fan 1`, `Fan 2`… |

Values are in millidegrees Celsius. The top bar value is read every tick (one small file
per sensor). A temperature input is used only while it reads a plausible value, above 0 °C
and below 125 °C: some sensors exist without measuring anything (virtual machines' NVMe
drives read -273.15 °C, which is 0 K, or 0 °C; some firmware uses 127 °C for "invalid").
Discovery leaves them out, and a sensor that starts reporting such values later fails its
read, so discovery runs again without it.

The dropdown's list (detail only) is deliberately short: CPU package, CPU cores (average),
each SSD (NVMe named from the hwmon `device` link, e.g. `SSD nvme0`; SATA as `SSD sda`), the
Wi-Fi card (`iwlwifi*`), and the fans. It is rebuilt each time the dropdown opens
(a few dozen small reads), so drives and fans that appeared since are picked up. Left out:

- ACPI thermal zones, the chipset (`pch_*`) and duplicate readings from laptop firmware
  drivers, to keep the list short;
- on desktop motherboards, fan headers that neither spin nor have a label: those chips
  (`nct6775`, `it87`) report a bank of every header (often 5 to 7), most of them empty and
  reading 0 RPM. A desktop fan that is stopped when the dropdown opens appears the next time
  it is opened while spinning. A laptop's fans (one or two per device) are always listed,
  even when they stand still at idle;
- hard disks: reading their temperature sends them a command, which can wake a disk from
  standby or keep it from spinning down;
- the devices of GPU drivers (`amdgpu`, `nouveau`, `radeon`: temperature and fans): g-stats
  does not monitor GPUs ([why](decisions.md#no-gpu-monitoring)), and reading a discrete
  GPU's sensors can wake it from its power-saving sleep;
- temperature sensors that report no real value (0 °C or less, 125 °C or more; see above).

SATA temperatures need the `drivetemp` kernel module, which Ubuntu does not load by
default (see [troubleshooting.md](troubleshooting.md#an-ssd-is-missing-from-sensors)).

## Top processes

One scan of `/proc` every 3 s while the dropdown is open, never while it is closed.

| Value | Source | Notes |
| --- | --- | --- |
| CPU | `/proc/<pid>/stat` | `utime + stime` delta over the delta of the machine's total CPU time (`/proc/stat`), so values are shares of the whole machine and add up to the total usage. A process is identified by pid **and** start time, so a reused pid does not inherit counters. Only the needed fields are parsed (others can be negative, such as `priority` and `nice`). |
| Memory | `/proc/<pid>/statm` | `resident - shared` pages × page size: the figure GNOME System Monitor's "Memory" column shows. Plain RSS counts shared libraries and buffers in every process, which grossly overstates a group such as a browser. **Not** `smaps_rollup`: that walks every memory mapping under the mmap lock, is far more expensive, and was a source of TopHat's stutter. |
| Name | `comm` from `stat`, improved from `cmdline` | `cmdline` is read only for the rows shown. A truncated `comm` (15 bytes) is completed from the executable name, and a `comm` without any letter (some programs set it to their version, such as `2.1.352`) is replaced by a name from `argv[0]`: its first word when the program rewrote its arguments (`claude bg-pty-host`), or the nearest non-generic folder when the executable file itself is named after a version (`…/claude/versions/2.1.352` → `claude`). That costs one extra read, for those processes only. A single interpreter process (`python3 sync.py`) shows its script name; a group keeps the interpreter's name. |
| Grouping | — | Always on: processes with the same `comm` are merged, and their CPU and memory summed. `count` says how many. The tables show the top four. |

Kernel threads (`PF_KTHREAD`) are skipped. Processes of other users are included: `stat` and
`statm` are world-readable. A scan of ~400 processes reads ~800 files, mostly kernel time.
See [performance.md](performance.md) for its cost.

## Battery

Read by the extension from UPower (the service behind GNOME's battery icon) on the system
bus, not from `/sys/class/power_supply` by the daemon, because of what was measured on the
reference ThinkPad (2026-12-18, on battery):

| | sysfs (`BAT0/power_now` etc.) | UPower |
| --- | --- | --- |
| Cost of a fresh reading | ~7 ms of wall time, **~2.5 ms of CPU**: the ACPI battery driver evaluates `_BST` through the embedded controller (results are cached for `battery.cache_time` = 1000 ms) | Nothing for g-stats: UPower polls the battery anyway, for GNOME's own icon |
| How often the value changes | `power_now` changed 8 times in 59 s (the EC updates it every ~7.5 s): 1 s reads would mostly repeat themselves | Published about every 30 s on battery, with `PropertiesChanged` signals |
| Time remaining | Would need our own estimate | Smoothed by UPower; the same figure GNOME shows |
| Peripheral batteries | `hidpp_battery_1` (a wireless mouse) is type `Battery` too, with `scope = Device` | Left out of the display device; skipped by `PowerSupply = false` |

Everything is readable without root either way (the sysfs files are `0444`).

| Value | Source |
| --- | --- |
| State, level, watts, time left | `org.freedesktop.UPower.Device` on `/org/freedesktop/UPower/devices/DisplayDevice` (all system batteries combined): `State`, `Percentage`, `EnergyRate` (W), `TimeToEmpty`, `TimeToFull` (s, 0 = unknown). The object GNOME Shell's battery indicator reads. |
| Health, cycles | Each device listed by `EnumerateDevices` with `Type` = battery (2) and `PowerSupply` = true: `EnergyFull` and `EnergyFullDesign` (Wh, summed over batteries, so health is weighted by capacity), `ChargeCycles` (0 or −1 = unknown). Devices are listed again on `DeviceAdded` / `DeviceRemoved` (a swappable second battery). |

## Power mode

Read by the extension, not the daemon (see [architecture.md](architecture.md)): the
`ActiveProfile` property of power-profiles-daemon's `org.freedesktop.UPower.PowerProfiles`
interface, on the system bus at `/org/freedesktop/UPower/PowerProfiles`. That is the
interface GNOME Shell 50's Power Mode menu uses (`ui/status/powerProfiles.js`); older
power-profiles-daemon releases only offered the name `net.hadess.PowerProfiles`, which
GNOME 50 no longer uses either. Values are `power-saver`, `balanced` and `performance`;
only `power-saver` matters to g-stats. The proxy follows property changes and the service
appearing or disappearing, and never starts the service itself.

## Not available without root (checked on Ubuntu 26.04)

- CPU package power (RAPL, `/sys/class/powercap/intel-rapl:0/energy_uj`): root only since
  the 2020 PLATYPUS fix.
- Per-process network traffic.
- Per-process disk I/O of other users' processes (`/proc/<pid>/io`).

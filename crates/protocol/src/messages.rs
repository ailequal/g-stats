use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::Config;

/// A message written by the daemon to its stdout, one JSON object per line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
#[expect(
    clippy::large_enum_variant,
    reason = "one message is built per tick and serialized right away; boxing buys nothing"
)]
pub enum DaemonMessage {
    /// First message after start-up.
    Hello {
        /// See [`crate::PROTOCOL_VERSION`].
        protocol: u32,
        /// Daemon version (`CARGO_PKG_VERSION`).
        version: String,
    },
    /// The effective configuration. Sent right after `hello` and again after every reload.
    Config {
        config: Config,
        /// Problems found while loading the file (unknown keys are errors, out-of-range
        /// values are clamped and reported here). Empty when the file is clean.
        warnings: Vec<String>,
    },
    /// One sampling tick.
    Sample(Sample),
    /// A non-fatal problem the user should know about (for example an unreadable config).
    Error { message: String },
    /// Reply to `ensure_config_file`: the configuration file exists at `path`.
    ConfigFile { path: String },
    /// The refresh interval in effect. Sent after the first `config`, then whenever it
    /// changes: a new `interval_ms`, or the power mode entering or leaving "Power Saver"
    /// (see `set_power_saver`).
    Interval {
        interval_ms: u32,
        /// Whether the power saver interval is the one in effect.
        power_saver: bool,
    },
}

/// A message written by the extension to the daemon's stdin, one JSON object per line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum ClientMessage {
    /// Turns the expensive "detail" readers (top processes, sensors list, ...) on while the
    /// dropdown is open, and off again when it closes.
    SetDetail { enabled: bool },
    /// Asks the daemon to write the documented default configuration if the file does not
    /// exist yet (it never overwrites), and to reply with a `config_file` message. Used by
    /// the dropdown's "Edit configuration" button.
    EnsureConfigFile,
    /// GNOME's power mode entered (`true`) or left (`false`) "Power Saver". The daemon
    /// switches to `power_saver_interval_ms` and back. Sent again after every daemon start.
    SetPowerSaver { enabled: bool },
}

/// Data collected during one tick. Each section is `null` when its module is disabled or
/// its data is not available yet (rates need two ticks).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Sample {
    /// Monotonic tick counter, starting at 0.
    pub seq: u32,
    pub cpu: Option<CpuSample>,
    pub memory: Option<MemorySample>,
    pub network: Option<NetworkSample>,
    pub sensors: Option<SensorsSample>,
    /// Extra data for the dropdown; present only while it is open (detail mode).
    pub detail: Option<Detail>,
}

/// CPU utilization over the last tick. All values are fractions in `0.0..=1.0`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CpuSample {
    /// Busy time over total time, all CPUs.
    pub usage: f32,
    /// User + nice.
    pub user: f32,
    /// System + IRQ + soft IRQ.
    pub system: f32,
    /// Time spent idle while waiting for I/O.
    pub iowait: f32,
    /// One value per bar: per physical core when SMT siblings are merged, otherwise per
    /// logical CPU. Ordered by the lowest CPU id of each bar.
    pub cores: Vec<f32>,
}

/// Memory and swap usage, in bytes.
///
/// Byte counts are `u64` here but plain `number` in TypeScript: JSON numbers are doubles,
/// exact up to 2^53 bytes (8 PiB), far above any real memory size.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MemorySample {
    #[ts(type = "number")]
    pub total: u64,
    /// `total - available`, the definition GNOME System Monitor and `free(1)` use.
    #[ts(type = "number")]
    pub used: u64,
    /// The kernel's estimate of memory usable without swapping (`MemAvailable`).
    #[ts(type = "number")]
    pub available: u64,
    #[ts(type = "number")]
    pub swap_total: u64,
    #[ts(type = "number")]
    pub swap_used: u64,
}

/// Throughput of the monitored interface over the last tick.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NetworkSample {
    /// The monitored interface; `null` when offline (no default route) or not present.
    pub interface: Option<String>,
    /// Received bytes per second.
    #[ts(type = "number")]
    pub rx_rate: u64,
    /// Transmitted bytes per second.
    #[ts(type = "number")]
    pub tx_rate: u64,
}

/// Temperatures, in degrees Celsius (the extension converts for display).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SensorsSample {
    /// The CPU temperature selected by `sensors.source`; `null` without a supported sensor.
    pub cpu_temp: Option<f32>,
}

/// Data only the dropdown shows. Collected only in detail mode, so the readers that produce
/// it (a scan of every process, sensor list, addresses) cost nothing while it is closed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Detail {
    pub cpu: CpuDetail,
    pub memory: MemoryDetail,
    pub network: NetworkDetail,
    pub sensors: Vec<SensorReading>,
    /// `null` until the first process scan (the first tick in detail mode).
    pub processes: Option<Processes>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CpuDetail {
    /// Mean current frequency over all CPUs, in MHz.
    pub frequency_mhz: Option<u32>,
    /// Load average over 1, 5 and 15 minutes.
    pub load: Option<[f32; 3]>,
    /// Seconds since boot.
    #[ts(type = "number | null")]
    pub uptime_s: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MemoryDetail {
    /// Share of the last 10 s during which some task waited for memory (PSI `some avg10`),
    /// in percent. `null` on kernels without PSI.
    pub pressure: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NetworkDetail {
    pub ipv4: Option<String>,
    /// First global (not link-local) IPv6 address.
    pub ipv6: Option<String>,
    /// Wi-Fi signal level in dBm; `null` for wired interfaces.
    pub signal_dbm: Option<i32>,
    /// Bytes received since the interface came up.
    #[ts(type = "number | null")]
    pub rx_total: Option<u64>,
    /// Bytes transmitted since the interface came up.
    #[ts(type = "number | null")]
    pub tx_total: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SensorKind {
    /// Degrees Celsius.
    Temperature,
    /// Revolutions per minute.
    Fan,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SensorReading {
    pub label: String,
    pub kind: SensorKind,
    pub value: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Processes {
    /// Highest CPU users first. Empty on the first scan (CPU needs two readings).
    pub by_cpu: Vec<ProcessUsage>,
    /// Largest resident memory first.
    pub by_memory: Vec<ProcessUsage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProcessUsage {
    /// The process (or, for a group, its busiest member).
    pub pid: u32,
    pub name: String,
    /// Number of processes merged into this row (1 when grouping is off).
    pub count: u32,
    /// Share of the whole machine's CPU time over the last tick, `0..1` (the values of all
    /// processes add up to the total CPU usage).
    pub cpu: f32,
    /// Resident memory in bytes.
    #[ts(type = "number")]
    pub memory: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_is_internally_tagged() {
        let msg = DaemonMessage::Sample(Sample {
            seq: 7,
            ..Sample::default()
        });
        let json = serde_json::to_string(&msg).unwrap();
        assert_eq!(
            json,
            r#"{"type":"sample","seq":7,"cpu":null,"memory":null,"network":null,"sensors":null,"detail":null}"#
        );
    }

    #[test]
    fn client_message_round_trips() {
        let json = r#"{"type":"set_detail","enabled":true}"#;
        let msg: ClientMessage = serde_json::from_str(json).unwrap();
        assert_eq!(msg, ClientMessage::SetDetail { enabled: true });

        let json = r#"{"type":"set_power_saver","enabled":false}"#;
        let msg: ClientMessage = serde_json::from_str(json).unwrap();
        assert_eq!(msg, ClientMessage::SetPowerSaver { enabled: false });
    }

    #[test]
    fn interval_message_format() {
        let msg = DaemonMessage::Interval {
            interval_ms: 2000,
            power_saver: true,
        };
        assert_eq!(
            serde_json::to_string(&msg).unwrap(),
            r#"{"type":"interval","interval_ms":2000,"power_saver":true}"#
        );
    }
}

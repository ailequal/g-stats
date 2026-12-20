//! Types shared by the g-stats daemon and the GNOME Shell extension.
//!
//! Everything here is serialized as JSON, one message per line, over the daemon's
//! stdin/stdout (see `docs/protocol.md`). The TypeScript counterparts in
//! `extension/src/generated/` are generated from these definitions with `ts-rs`
//! (`just gen-types`), so this crate is the single source of truth for the wire format
//! and for the configuration schema.

mod config;
mod messages;

pub use config::{
    Config, CpuConfig, DEFAULT_CONFIG_TOML, NetworkConfig, PanelBox, PanelConfig, PanelStyle,
    SensorsConfig, TemperatureSource, TemperatureUnit, WidgetKind,
};
pub use messages::{
    ClientMessage, CpuDetail, CpuSample, DaemonMessage, Detail, MemoryDetail, MemorySample,
    NetworkDetail, NetworkSample, ProcessUsage, Processes, Sample, SensorKind, SensorReading,
    SensorsSample,
};

/// Version of the line protocol. Bumped only on incompatible changes; adding optional
/// fields is not an incompatible change.
pub const PROTOCOL_VERSION: u32 = 1;

//! The configuration file schema.
//!
//! The daemon parses `config.toml` into [`Config`] and forwards it to the extension in a
//! `config` message, so both sides always agree on the effective settings. The commented
//! reference file lives in `config/default.toml` and must stay in sync with
//! [`Config::default`]; a unit test enforces it.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The documented default configuration file, embedded in the daemon.
pub const DEFAULT_CONFIG_TOML: &str = include_str!("../../../config/default.toml");

const INTERVAL_MS_RANGE: std::ops::RangeInclusive<u32> = 250..=10_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct Config {
    /// Refresh interval of the top bar, in milliseconds.
    pub interval_ms: u32,
    /// Refresh interval while GNOME's power mode is "Power Saver", in milliseconds; `0`
    /// keeps `interval_ms`. Never makes refreshing faster (see [`Config::interval_for`]).
    pub power_saver_interval_ms: u32,
    pub panel: PanelConfig,
    pub network: NetworkConfig,
    pub cpu: CpuConfig,
    pub sensors: SensorsConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct PanelConfig {
    #[serde(rename = "box")]
    pub panel_box: PanelBox,
    pub position: u32,
    pub widgets: Vec<WidgetKind>,
    /// How the top bar widgets are drawn.
    pub style: PanelStyle,
}

/// Look of the top bar widgets. Both show the same data in the same layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PanelStyle {
    /// Sized like the shell's own status icons (16 px), with symbolic CPU and RAM icons and
    /// up/down arrows that light up with network traffic.
    Gnome,
    /// Like Stats on macOS: stacked "RAM"/"CPU" letters, taller frames, and dots that
    /// dim with network traffic.
    Stats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum PanelBox {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WidgetKind {
    Network,
    Memory,
    Cpu,
    Sensors,
    /// The laptop's power draw. Read by the extension from `UPower`, not by the daemon.
    Battery,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct NetworkConfig {
    /// `"auto"` or an interface name.
    pub interface: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct CpuConfig {
    pub per_core: bool,
    pub merge_smt: bool,
    /// Lightly smooth the top bar's CPU bars (fast rise, slow fall, pixel hysteresis). The
    /// dropdown always shows the raw values.
    pub smoothing: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
#[ts(export)]
pub struct SensorsConfig {
    pub source: TemperatureSource,
    pub unit: TemperatureUnit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TemperatureSource {
    CpuAverage,
    CpuPackage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum TemperatureUnit {
    Celsius,
    Fahrenheit,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            interval_ms: 1000,
            power_saver_interval_ms: 2000,
            panel: PanelConfig::default(),
            network: NetworkConfig::default(),
            cpu: CpuConfig::default(),
            sensors: SensorsConfig::default(),
        }
    }
}

impl Default for PanelConfig {
    fn default() -> Self {
        Self {
            panel_box: PanelBox::Right,
            position: 0,
            widgets: vec![
                WidgetKind::Network,
                WidgetKind::Memory,
                WidgetKind::Cpu,
                WidgetKind::Sensors,
            ],
            style: PanelStyle::Gnome,
        }
    }
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            interface: "auto".to_owned(),
        }
    }
}

impl Default for CpuConfig {
    fn default() -> Self {
        Self {
            per_core: true,
            merge_smt: true,
            smoothing: true,
        }
    }
}

impl Default for SensorsConfig {
    fn default() -> Self {
        Self {
            source: TemperatureSource::CpuAverage,
            unit: TemperatureUnit::Celsius,
        }
    }
}

impl Config {
    /// The refresh interval in effect, in milliseconds: `power_saver_interval_ms` while the
    /// power mode is "Power Saver", if that is set (non-zero) and slower than `interval_ms`.
    #[must_use]
    pub fn interval_for(&self, power_saver: bool) -> u32 {
        if power_saver {
            self.interval_ms.max(self.power_saver_interval_ms)
        } else {
            self.interval_ms
        }
    }

    /// Parses a configuration file. Syntax errors, wrong types and unknown keys are errors;
    /// out-of-range values are clamped and described in the returned warnings.
    ///
    /// # Errors
    /// Returns the TOML deserialization error, whose message points at the offending line.
    pub fn from_toml(text: &str) -> Result<(Self, Vec<String>), toml::de::Error> {
        let config: Self = toml::from_str(text)?;
        Ok(config.clamped())
    }

    /// Clamps out-of-range values, returning a warning for each one.
    #[must_use]
    pub fn clamped(mut self) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();

        let interval = self
            .interval_ms
            .clamp(*INTERVAL_MS_RANGE.start(), *INTERVAL_MS_RANGE.end());
        if interval != self.interval_ms {
            warnings.push(format!(
                "interval_ms = {} is out of range {}-{}; using {interval}",
                self.interval_ms,
                INTERVAL_MS_RANGE.start(),
                INTERVAL_MS_RANGE.end(),
            ));
            self.interval_ms = interval;
        }

        if self.power_saver_interval_ms != 0 {
            let saver = self
                .power_saver_interval_ms
                .clamp(*INTERVAL_MS_RANGE.start(), *INTERVAL_MS_RANGE.end());
            if saver != self.power_saver_interval_ms {
                warnings.push(format!(
                    "power_saver_interval_ms = {} is out of range {}-{} (or 0 to turn it off); using {saver}",
                    self.power_saver_interval_ms,
                    INTERVAL_MS_RANGE.start(),
                    INTERVAL_MS_RANGE.end(),
                ));
                self.power_saver_interval_ms = saver;
            }
        }

        let listed = self.panel.widgets.len();
        let mut seen = Vec::with_capacity(listed);
        self.panel.widgets.retain(|w| {
            let first = !seen.contains(w);
            seen.push(*w);
            first
        });
        if self.panel.widgets.len() != listed {
            warnings.push("panel.widgets lists a widget more than once; duplicates ignored".into());
        }

        (self, warnings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_saver_interval_only_ever_slows_refreshing() {
        let mut config = Config::default();
        assert_eq!(config.interval_for(false), 1000);
        assert_eq!(config.interval_for(true), 2000);

        // Already slower than the power saver interval: kept as is.
        config.interval_ms = 5000;
        assert_eq!(config.interval_for(true), 5000);

        // 0 turns the power saver interval off.
        config.interval_ms = 1000;
        config.power_saver_interval_ms = 0;
        assert_eq!(config.interval_for(true), 1000);
    }

    #[test]
    fn power_saver_interval_is_clamped_but_zero_is_kept() {
        let (config, warnings) = Config::from_toml("power_saver_interval_ms = 100\n").unwrap();
        assert_eq!(config.power_saver_interval_ms, 250);
        assert_eq!(warnings.len(), 1);
        assert!(
            warnings[0].contains("power_saver_interval_ms"),
            "{warnings:?}"
        );

        let (config, warnings) = Config::from_toml("power_saver_interval_ms = 0\n").unwrap();
        assert_eq!(config.power_saver_interval_ms, 0);
        assert_eq!(warnings, Vec::<String>::new());
    }

    #[test]
    fn default_file_matches_default_struct() {
        let (parsed, warnings) = Config::from_toml(DEFAULT_CONFIG_TOML).unwrap();
        assert_eq!(parsed, Config::default());
        assert_eq!(warnings, Vec::<String>::new());
    }

    #[test]
    fn example_files_are_valid() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/examples");
        let mut checked = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "toml") {
                let text = std::fs::read_to_string(&path).unwrap();
                let (config, warnings) = Config::from_toml(&text)
                    .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
                assert_eq!(warnings, Vec::<String>::new(), "{}", path.display());
                if path.file_stem().is_some_and(|s| s == "vanilla") {
                    // The vanilla example is the defaults, every option written out.
                    assert_eq!(
                        config,
                        Config::default(),
                        "vanilla.toml is not the defaults"
                    );
                    let written = leaves(&Config::from_toml(&text).unwrap().0);
                    let table: toml::Table = toml::from_str(&text).unwrap();
                    for (path, _) in written {
                        let mut node = Some(&table);
                        let mut parts = path.split('.').peekable();
                        while let Some(part) = parts.next() {
                            let value = node.and_then(|t| t.get(part));
                            assert!(value.is_some(), "vanilla.toml does not write `{path}`");
                            node = if parts.peek().is_some() {
                                value.and_then(toml::Value::as_table)
                            } else {
                                None
                            };
                        }
                    }
                } else {
                    assert_ne!(
                        config,
                        Config::default(),
                        "{} changes nothing",
                        path.display()
                    );
                }
                checked += 1;
            }
        }
        assert!(checked >= 7, "only {checked} examples found");
    }

    /// Flattens a configuration into `section.key` → value (lists stay whole).
    fn leaves(config: &Config) -> Vec<(String, serde_json::Value)> {
        fn walk(
            prefix: &str,
            value: serde_json::Value,
            out: &mut Vec<(String, serde_json::Value)>,
        ) {
            match value {
                serde_json::Value::Object(map) => {
                    for (key, value) in map {
                        let path = if prefix.is_empty() {
                            key
                        } else {
                            format!("{prefix}.{key}")
                        };
                        walk(&path, value, out);
                    }
                }
                leaf => out.push((prefix.to_owned(), leaf)),
            }
        }
        let mut out = Vec::new();
        walk("", serde_json::to_value(config).unwrap(), &mut out);
        out
    }

    /// The examples together show off every option: each key is changed from its default in
    /// at least one example, and every value of a choice (and the special values `0`, the
    /// maximum, and the `battery` widget) appears somewhere. `default.toml` shows the defaults.
    #[test]
    fn examples_together_show_every_option_and_value() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/examples");
        let examples: Vec<Config> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "toml"))
            .map(|p| {
                Config::from_toml(&std::fs::read_to_string(p).unwrap())
                    .unwrap()
                    .0
            })
            .collect();
        let mut seen: std::collections::BTreeMap<String, Vec<serde_json::Value>> =
            std::collections::BTreeMap::new();
        for config in examples.iter().chain([&Config::default()]) {
            for (path, value) in leaves(config) {
                let values = seen.entry(path).or_default();
                if !values.contains(&value) {
                    values.push(value);
                }
            }
        }

        // Every key takes at least one value other than its default.
        for (path, values) in &seen {
            assert!(
                values.len() >= 2,
                "no example changes `{path}` (only {values:?})"
            );
        }

        let has = |path: &str, value: serde_json::Value| {
            assert!(
                seen[path].contains(&value),
                "no example uses `{path} = {value}`; seen: {:?}",
                seen[path]
            );
        };
        for value in ["left", "center", "right"] {
            has("panel.box", value.into());
        }
        for value in ["gnome", "stats"] {
            has("panel.style", value.into());
        }
        for value in ["cpu_average", "cpu_package"] {
            has("sensors.source", value.into());
        }
        for value in ["celsius", "fahrenheit"] {
            has("sensors.unit", value.into());
        }
        has("power_saver_interval_ms", 0.into());
        let widget_lists = &seen["panel.widgets"];
        for kind in ["network", "memory", "cpu", "sensors", "battery"] {
            assert!(
                widget_lists
                    .iter()
                    .any(|list| list.as_array().unwrap().contains(&kind.into())),
                "no example shows the `{kind}` widget"
            );
        }
    }

    /// The edge-case files in `config/tests/`, each with the result it must produce. The
    /// headless smoke test (`just smoke-configs`) also renders each of them.
    #[test]
    fn edge_case_files_behave_as_documented() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/tests");
        let read = |name: &str| std::fs::read_to_string(format!("{dir}/{name}.toml")).unwrap();
        let defaults = Config::default();

        let (config, warnings) = Config::from_toml(&read("empty-widgets")).unwrap();
        assert_eq!(config.panel.widgets, Vec::<WidgetKind>::new());
        assert_eq!(
            (config.interval_ms, warnings.len()),
            (defaults.interval_ms, 0)
        );

        let text = read("invalid-key");
        let err = Config::from_toml(&text).unwrap_err();
        assert!(err.message().contains("unknown field `per_cor`"), "{err}");
        let line = text[..err.span().unwrap().start].matches('\n').count() + 1;
        assert_eq!(line, 7, "the file's comment promises line 7");

        let (config, warnings) = Config::from_toml(&read("fastest")).unwrap();
        assert_eq!((config.interval_ms, warnings.len()), (250, 0));

        let (config, warnings) = Config::from_toml(&read("left-reordered")).unwrap();
        assert_eq!(config.panel.panel_box, PanelBox::Left);
        assert_eq!(config.panel.position, 10);
        assert_eq!(
            config.panel.widgets,
            [
                WidgetKind::Sensors,
                WidgetKind::Cpu,
                WidgetKind::Memory,
                WidgetKind::Network
            ]
        );
        assert_eq!(
            (config.sensors.unit, warnings.len()),
            (TemperatureUnit::Fahrenheit, 0)
        );

        // Every file in the directory must be covered above.
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| {
                std::path::Path::new(n)
                    .extension()
                    .is_some_and(|e| e == "toml")
            })
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "empty-widgets.toml",
                "fastest.toml",
                "invalid-key.toml",
                "left-reordered.toml"
            ],
            "a new file in config/tests/ needs its expectations here"
        );
    }

    #[test]
    fn empty_file_means_defaults() {
        let (parsed, _) = Config::from_toml("").unwrap();
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let err = Config::from_toml("[cpu]\nper_cor = false\n").unwrap_err();
        assert!(err.to_string().contains("per_cor"), "{err}");
    }

    #[test]
    fn out_of_range_values_are_clamped_with_warnings() {
        let (parsed, warnings) =
            Config::from_toml("interval_ms = 10\npower_saver_interval_ms = 99999\n").unwrap();
        assert_eq!(parsed.interval_ms, 250);
        assert_eq!(parsed.power_saver_interval_ms, 10_000);
        assert_eq!(warnings.len(), 2);
    }

    #[test]
    fn the_dropdown_has_no_configuration() {
        // The dropdown is the same for every configuration (docs/decisions.md): a [dropdown]
        // section is an unknown key like any other.
        let err = Config::from_toml("[dropdown]\ntop_processes = 8\n")
            .unwrap_err()
            .to_string();
        assert!(err.contains("dropdown"), "{err}");
    }

    #[test]
    fn duplicate_widgets_are_dropped() {
        let (parsed, _) =
            Config::from_toml("[panel]\nwidgets = [\"cpu\", \"memory\", \"cpu\"]\n").unwrap();
        assert_eq!(
            parsed.panel.widgets,
            vec![WidgetKind::Cpu, WidgetKind::Memory]
        );
    }
}

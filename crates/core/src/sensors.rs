//! CPU temperature from the hwmon sysfs interface (`/sys/class/hwmon`).
//!
//! `hwmonN` numbers are assigned in probe order and change between boots, so sensors are
//! found by driver `name` and channel `label`, never by number:
//!
//! | Driver | Package sensor | Per-core sensors | Kernel docs |
//! | --- | --- | --- | --- |
//! | `coretemp` (Intel) | `Package id N` | `Core N` | `Documentation/hwmon/coretemp.rst` |
//! | `k10temp` (AMD) | `Tdie`, else `Tctl` | `Tccd1`…`Tccd8` (per chiplet) | `Documentation/hwmon/k10temp.rst` |
//! | `zenpower` (AMD, out of tree) | `Tdie`, else `Tctl` | `Tccd1`… | — |
//!
//! Inputs are in millidegrees Celsius (`Documentation/hwmon/sysfs-interface.rst`).
//!
//! Some sensors exist but report no real temperature: virtual machines' `NVMe` drives read
//! -273.15 °C (0 K) or 0 °C, and some firmware uses values such as 127 °C for "invalid".
//! Discovery leaves out every temperature input whose reading is not plausible
//! ([`plausible_celsius`]), so such a sensor never reaches the top bar or the dropdown.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use g_stats_protocol::{SensorKind, SensorReading, SensorsSample, TemperatureSource};

use crate::Root;

/// Temperatures a working sensor can report, in °C: above freezing (a sensor reading 0 °C
/// or less reports nothing) and below 125 °C (no CPU or SSD runs that hot; firmware uses
/// values like 127 °C to mean "invalid").
const PLAUSIBLE_CELSIUS: std::ops::Range<f32> = 0.001..125.0;

/// Whether a temperature reading in °C can come from a working sensor.
#[must_use]
pub fn plausible_celsius(celsius: f32) -> bool {
    PLAUSIBLE_CELSIUS.contains(&celsius)
}

/// Whether a `temp*_input` file exists and currently reads a plausible temperature.
fn plausible_input(root: &Root, path: &PathBuf, buf: &mut String) -> bool {
    read_celsius(root, path, buf).is_some()
}

/// How long to wait before looking for sensors again when none were found.
pub const REDISCOVER_AFTER: Duration = Duration::from_secs(30);

const CPU_DRIVERS: [&str; 3] = ["coretemp", "k10temp", "zenpower"];

/// The CPU temperature inputs found on this machine, as paths relative to the root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CpuSensors {
    /// Package (or die) sensors, one per socket.
    pub packages: Vec<PathBuf>,
    /// Per-core (Intel) or per-chiplet (AMD) sensors.
    pub cores: Vec<PathBuf>,
}

impl CpuSensors {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.packages.is_empty() && self.cores.is_empty()
    }
}

/// Classifies one channel label of a CPU driver.
fn classify(label: &str) -> Option<Channel> {
    if label.starts_with("Package id") || label == "Tdie" {
        Some(Channel::Package(0))
    } else if label == "Tctl" {
        // Tctl may carry an offset on some Ryzen parts; use it only when there is no Tdie.
        Some(Channel::Package(1))
    } else if label.starts_with("Core ") || label.starts_with("Tccd") {
        Some(Channel::Core)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Channel {
    /// A package-level sensor; lower numbers are preferred.
    Package(u8),
    Core,
}

/// Scans `sys/class/hwmon` for CPU temperature sensors.
///
/// # Errors
/// Only if the hwmon class directory itself cannot be listed.
pub fn discover_cpu_sensors(root: &Root) -> io::Result<CpuSensors> {
    let mut sensors = CpuSensors::default();
    for dir in hwmon_dirs(root)? {
        let Ok(name) = root.read_trimmed(dir.join("name")) else {
            continue;
        };
        if !CPU_DRIVERS.contains(&name.as_str()) {
            continue;
        }

        let mut best_package: Option<(u8, PathBuf)> = None;
        let mut buf = String::new();
        for channel in 1..=64 {
            let input = dir.join(format!("temp{channel}_input"));
            if !root.path(&input).exists() || !plausible_input(root, &input, &mut buf) {
                continue;
            }
            let label = root
                .read_trimmed(dir.join(format!("temp{channel}_label")))
                .ok();
            // An unlabeled k10temp temp1 is Tctl on old kernels.
            let kind = match label.as_deref() {
                Some(label) => classify(label),
                None if channel == 1 => Some(Channel::Package(1)),
                None => None,
            };
            match kind {
                Some(Channel::Package(rank)) => {
                    if best_package.as_ref().is_none_or(|(r, _)| rank < *r) {
                        best_package = Some((rank, input));
                    }
                }
                Some(Channel::Core) => sensors.cores.push(input),
                None => {}
            }
        }
        if let Some((_, input)) = best_package {
            sensors.packages.push(input);
        }
    }
    Ok(sensors)
}

/// Reads one `temp*_input` file and converts millidegrees to degrees Celsius; `None` when it
/// cannot be read or the value is not plausible (then the sampler looks for sensors again,
/// and discovery leaves this one out).
fn read_celsius(root: &Root, path: &PathBuf, buf: &mut String) -> Option<f32> {
    root.read_into(path, buf).ok()?;
    let millidegrees: i64 = buf.trim().parse().ok()?;
    let celsius = millidegrees as f32 / 1000.0;
    plausible_celsius(celsius).then_some(celsius)
}

/// Reads the CPU temperature selected in the configuration once per tick.
#[derive(Debug)]
pub struct SensorsSampler {
    root: Root,
    source: TemperatureSource,
    sensors: CpuSensors,
    discovered_at: Option<Instant>,
    buf: String,
}

impl SensorsSampler {
    #[must_use]
    pub fn new(root: Root, source: TemperatureSource) -> Self {
        Self {
            root,
            source,
            sensors: CpuSensors::default(),
            discovered_at: None,
            buf: String::with_capacity(16),
        }
    }

    pub fn set_source(&mut self, source: TemperatureSource) {
        self.source = source;
    }

    /// The sensors in use (empty until the first sample).
    #[must_use]
    pub fn sensors(&self) -> &CpuSensors {
        &self.sensors
    }

    /// Reads the configured temperature at time `now`. `cpu_temp` is `null` when the machine
    /// exposes no supported sensor.
    pub fn sample(&mut self, now: Instant) -> SensorsSample {
        let due = match self.discovered_at {
            None => true,
            Some(at) => self.sensors.is_empty() && now.duration_since(at) >= REDISCOVER_AFTER,
        };
        if due {
            self.rediscover(now);
        }

        let mut value = self.read();
        if value.is_none() && !self.sensors.is_empty() {
            // A driver was reloaded and the hwmonN numbers moved: look again once.
            self.rediscover(now);
            value = self.read();
        }
        SensorsSample { cpu_temp: value }
    }

    fn rediscover(&mut self, now: Instant) {
        self.discovered_at = Some(now);
        self.sensors = discover_cpu_sensors(&self.root).unwrap_or_default();
    }

    fn read(&mut self) -> Option<f32> {
        let Self {
            root,
            sensors,
            buf,
            source,
            ..
        } = self;
        match source {
            TemperatureSource::CpuPackage => {
                aggregate(root, &sensors.packages, buf).map(|stats| stats.max)
            }
            // AMD parts without per-chiplet sensors only have the package reading.
            TemperatureSource::CpuAverage => aggregate(root, &sensors.cores, buf)
                .or_else(|| aggregate(root, &sensors.packages, buf))
                .map(|stats| stats.sum / stats.count as f32),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Stats {
    sum: f32,
    max: f32,
    count: usize,
}

/// Reads every path; `None` if there are none or any read fails (so a driver reload is
/// noticed instead of silently averaging fewer sensors).
fn aggregate(root: &Root, paths: &[PathBuf], buf: &mut String) -> Option<Stats> {
    if paths.is_empty() {
        return None;
    }
    let mut stats = Stats {
        sum: 0.0,
        max: f32::MIN,
        count: 0,
    };
    for path in paths {
        let value = read_celsius(root, path, buf)?;
        stats.sum += value;
        stats.max = stats.max.max(value);
        stats.count += 1;
    }
    Some(stats)
}

/// One entry of the dropdown's sensor list: a label and the inputs averaged into it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensorSpec {
    pub label: String,
    pub kind: SensorKind,
    pub inputs: Vec<PathBuf>,
}

/// The block device name of a `drivetemp` hwmon device (`sda`) if it is an SSD; `None` for
/// a hard disk or when it cannot be told. `device` links to the SCSI device, which lists its
/// block device under `block/`.
fn sata_ssd_name(root: &Root, hwmon_dir: &Path) -> Option<String> {
    let block = fs::read_dir(root.path(hwmon_dir.join("device/block")))
        .ok()?
        .filter_map(Result::ok)
        .find_map(|e| e.file_name().into_string().ok())?;
    let rotational = root
        .read_trimmed(hwmon_dir.join(format!("device/block/{block}/queue/rotational")))
        .ok()?;
    (rotational == "0").then_some(block)
}

/// A hwmon device with at least this many fan inputs is a motherboard's bank of fan headers,
/// whose stopped, unlabeled entries are left out. Laptops report one or two fans.
const FAN_HEADER_BANK: usize = 3;

/// hwmon devices of GPU drivers, left out of the sensor list.
const GPU_DRIVERS: [&str; 3] = ["amdgpu", "nouveau", "radeon"];

/// Builds the dropdown's sensor list: CPU package and core average, each SSD (`NVMe`, and SATA
/// through `drivetemp` when that module is loaded), the Wi-Fi card and the fans in use. Other
/// hwmon devices (ACPI zones, chipset, duplicates exposed by laptop firmware drivers) are left
/// out on purpose, to keep the list short.
///
/// Fans: a device with one or two fans (a laptop: `thinkpad`, `dell_smm`...) has real fans,
/// listed even while they stand still at idle (`0 RPM`). A device with a bank of three or
/// more ([`FAN_HEADER_BANK`]) is a desktop motherboard reporting every fan header, most of
/// them empty and reading 0 RPM: from those, a fan is listed when it spins at discovery or
/// has a firmware label. The list is rebuilt each time the dropdown opens
/// ([`SensorList::rediscover`]), so a desktop fan that starts later shows up next time.
///
/// SATA drives: only SSDs. Reading a hard disk's temperature sends it a command, which can
/// wake it from standby or keep it from spinning down.
///
/// GPU drivers' sensors (temperature and fans of `amdgpu`, `nouveau`, `radeon`) are skipped
/// too: g-stats does not monitor GPUs (docs/decisions.md, "No GPU monitoring"), and
/// reading a discrete GPU's sensors can wake it from its power-saving sleep.
///
/// # Errors
/// Only if the hwmon class directory itself cannot be listed.
pub fn discover_sensor_list(root: &Root) -> io::Result<Vec<SensorSpec>> {
    let cpu = discover_cpu_sensors(root)?;
    let mut list = Vec::new();
    if let Some(package) = cpu.packages.first() {
        list.push(spec(
            "CPU package",
            SensorKind::Temperature,
            vec![package.clone()],
        ));
    }
    if cpu.cores.len() > 1 {
        list.push(spec(
            "CPU cores (average)",
            SensorKind::Temperature,
            cpu.cores.clone(),
        ));
    }

    let mut drives = Vec::new();
    let mut wifi = Vec::new();
    let mut fans = Vec::new();
    let mut buf = String::new();
    for dir in hwmon_dirs(root)? {
        let Ok(name) = root.read_trimmed(dir.join("name")) else {
            continue;
        };
        if GPU_DRIVERS.contains(&name.as_str()) {
            continue;
        }
        let temp1 = dir.join("temp1_input");
        let has_temp = plausible_input(root, &temp1, &mut buf);
        match name.as_str() {
            "nvme" if has_temp => {
                // `device` links to the controller, e.g. `../../nvme0`.
                let device = fs::read_link(root.path(dir.join("device")))
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| "NVMe".to_owned());
                drives.push(spec(
                    &format!("SSD {device}"),
                    SensorKind::Temperature,
                    vec![temp1],
                ));
            }
            "drivetemp" if has_temp => {
                if let Some(block) = sata_ssd_name(root, &dir) {
                    drives.push(spec(
                        &format!("SSD {block}"),
                        SensorKind::Temperature,
                        vec![temp1],
                    ));
                }
            }
            n if n.starts_with("iwlwifi") && has_temp => {
                wifi.push(spec("Wi-Fi card", SensorKind::Temperature, vec![temp1]));
            }
            _ => {}
        }
        let channels: Vec<u32> = (1..=8)
            .filter(|c| root.path(dir.join(format!("fan{c}_input"))).exists())
            .collect();
        let header_bank = channels.len() >= FAN_HEADER_BANK;
        for channel in channels {
            let input = dir.join(format!("fan{channel}_input"));
            let label = root
                .read_trimmed(dir.join(format!("fan{channel}_label")))
                .ok();
            let spinning = root
                .read_trimmed(&input)
                .ok()
                .and_then(|rpm| rpm.parse::<u32>().ok())
                .is_some_and(|rpm| rpm > 0);
            // On a motherboard, an unlabeled fan that does not spin is most likely an empty
            // header. A laptop's fan that stands still is still a fan.
            if header_bank && label.is_none() && !spinning {
                continue;
            }
            let label = label.unwrap_or_else(|| "Fan".to_owned());
            fans.push(spec(&label, SensorKind::Fan, vec![input]));
        }
    }
    drives.sort_by(|a, b| a.label.cmp(&b.label));
    // Several unlabeled fans are numbered, so their rows can be told apart.
    if fans.iter().filter(|f| f.label == "Fan").count() > 1 {
        for (i, fan) in fans.iter_mut().filter(|f| f.label == "Fan").enumerate() {
            fan.label = format!("Fan {}", i + 1);
        }
    }
    list.extend(drives);
    list.extend(wifi);
    list.extend(fans);
    Ok(list)
}

fn spec(label: &str, kind: SensorKind, inputs: Vec<PathBuf>) -> SensorSpec {
    SensorSpec {
        label: label.to_owned(),
        kind,
        inputs,
    }
}

/// `sys/class/hwmon/hwmonN` directories, ordered by number.
fn hwmon_dirs(root: &Root) -> io::Result<Vec<PathBuf>> {
    let mut entries: Vec<(u32, PathBuf)> = fs::read_dir(root.path("sys/class/hwmon"))?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_prefix("hwmon")?.parse::<u32>().ok()?;
            Some((number, PathBuf::from("sys/class/hwmon").join(name)))
        })
        .collect();
    entries.sort();
    Ok(entries.into_iter().map(|(_, path)| path).collect())
}

/// Reads the dropdown's sensor list, rediscovering it when a read fails.
#[derive(Debug)]
pub struct SensorList {
    root: Root,
    specs: Option<Vec<SensorSpec>>,
    buf: String,
}

impl SensorList {
    #[must_use]
    pub fn new(root: Root) -> Self {
        Self {
            root,
            specs: None,
            buf: String::with_capacity(16),
        }
    }

    /// Forgets the list, so the next [`read`](Self::read) discovers it again. Called when the
    /// dropdown opens: discovery reads a few dozen small files, and picks up fans that started
    /// spinning and drives that appeared since the last time.
    pub fn rediscover(&mut self) {
        self.specs = None;
    }

    pub fn read(&mut self) -> Vec<SensorReading> {
        if let Some(readings) = self.try_read() {
            return readings;
        }
        // First call, or a driver moved: discover again and retry once.
        self.specs = discover_sensor_list(&self.root).ok();
        self.try_read().unwrap_or_default()
    }

    fn try_read(&mut self) -> Option<Vec<SensorReading>> {
        let Self { root, specs, buf } = self;
        let specs = specs.as_ref()?;
        specs
            .iter()
            .map(|spec| {
                let mut sum = 0.0;
                for input in &spec.inputs {
                    sum += match spec.kind {
                        // An implausible reading fails the whole read: the list is then
                        // discovered again, without that sensor.
                        SensorKind::Temperature => read_celsius(root, input, buf)?,
                        SensorKind::Fan => {
                            root.read_into(input, buf).ok()?;
                            buf.trim().parse::<f32>().ok()?
                        }
                    };
                }
                Some(SensorReading {
                    label: spec.label.clone(),
                    kind: spec.kind,
                    value: sum / spec.inputs.len() as f32,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/intel-laptop");

    fn temp_root(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("g-stats-sensors-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn hwmon(base: &std::path::Path, n: u32, name: &str, channels: &[(u32, Option<&str>, i64)]) {
        let dir = base.join(format!("sys/class/hwmon/hwmon{n}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("name"), format!("{name}\n")).unwrap();
        for (channel, label, millidegrees) in channels {
            fs::write(
                dir.join(format!("temp{channel}_input")),
                format!("{millidegrees}\n"),
            )
            .unwrap();
            if let Some(label) = label {
                fs::write(
                    dir.join(format!("temp{channel}_label")),
                    format!("{label}\n"),
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn discovers_intel_coretemp_in_the_fixture() {
        let sensors = discover_cpu_sensors(&Root::new(FIXTURE)).unwrap();
        assert_eq!(
            sensors.packages,
            vec![PathBuf::from("sys/class/hwmon/hwmon9/temp1_input")]
        );
        assert_eq!(sensors.cores.len(), 4);
        assert!(
            sensors
                .cores
                .iter()
                .all(|p| p.starts_with("sys/class/hwmon/hwmon9"))
        );
    }

    #[test]
    fn reads_average_and_package_from_fixture() {
        let root = Root::new(FIXTURE);
        let mut buf = String::new();
        let sensors = discover_cpu_sensors(&root).unwrap();
        let cores: Vec<f32> = sensors
            .cores
            .iter()
            .map(|p| read_celsius(&root, p, &mut buf).unwrap())
            .collect();
        let expected_avg = cores.iter().sum::<f32>() / cores.len() as f32;

        let mut sampler = SensorsSampler::new(root.clone(), TemperatureSource::CpuAverage);
        let avg = sampler.sample(Instant::now()).cpu_temp.unwrap();
        assert!((avg - expected_avg).abs() < 1e-4);
        assert!((20.0..110.0).contains(&avg), "{avg}");

        sampler.set_source(TemperatureSource::CpuPackage);
        let package = sampler.sample(Instant::now()).cpu_temp.unwrap();
        let expected = read_celsius(&root, &sensors.packages[0], &mut buf).unwrap();
        assert!((package - expected).abs() < f32::EPSILON);
    }

    #[test]
    fn amd_prefers_tdie_and_averages_chiplets() {
        let base = temp_root("amd");
        hwmon(&base, 0, "nvme", &[(1, Some("Composite"), 40_000)]);
        hwmon(
            &base,
            1,
            "k10temp",
            &[
                (1, Some("Tctl"), 70_000),
                (2, Some("Tdie"), 60_000),
                (3, Some("Tccd1"), 50_000),
                (4, Some("Tccd2"), 54_000),
            ],
        );
        let root = Root::new(&base);
        let sensors = discover_cpu_sensors(&root).unwrap();
        assert_eq!(
            sensors.packages,
            vec![PathBuf::from("sys/class/hwmon/hwmon1/temp2_input")]
        );

        let mut sampler = SensorsSampler::new(root.clone(), TemperatureSource::CpuAverage);
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, Some(52.0));
        sampler.set_source(TemperatureSource::CpuPackage);
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, Some(60.0));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn amd_without_chiplets_uses_the_package_for_the_average() {
        let base = temp_root("amd-old");
        hwmon(&base, 0, "k10temp", &[(1, None, 45_500)]);
        let mut sampler = SensorsSampler::new(Root::new(&base), TemperatureSource::CpuAverage);
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, Some(45.5));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn follows_renumbered_hwmon_devices() {
        let base = temp_root("renumber");
        hwmon(
            &base,
            3,
            "coretemp",
            &[
                (1, Some("Package id 0"), 40_000),
                (2, Some("Core 0"), 41_000),
            ],
        );
        let mut sampler = SensorsSampler::new(Root::new(&base), TemperatureSource::CpuAverage);
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, Some(41.0));

        // Driver reloaded: hwmon3 is gone, the same sensors are now hwmon7.
        fs::remove_dir_all(base.join("sys/class/hwmon/hwmon3")).unwrap();
        hwmon(
            &base,
            7,
            "coretemp",
            &[
                (1, Some("Package id 0"), 42_000),
                (2, Some("Core 0"), 43_000),
            ],
        );
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, Some(43.0));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn lists_the_fixture_sensors() {
        let root = Root::new(FIXTURE);
        let labels: Vec<String> = discover_sensor_list(&root)
            .unwrap()
            .into_iter()
            .map(|s| s.label)
            .collect();
        // The fixture stores hwmon dirs as plain directories, so `device` links are missing
        // and drives fall back to "SSD NVMe".
        assert_eq!(
            labels,
            [
                "CPU package",
                "CPU cores (average)",
                "SSD NVMe",
                "SSD NVMe",
                "Wi-Fi card",
                "Fan"
            ]
        );
        let mut list = SensorList::new(root);
        let readings = list.read();
        assert_eq!(readings.len(), 6);
        let fan = readings.last().unwrap();
        assert_eq!(fan.kind, SensorKind::Fan);
        assert!(
            readings[..5]
                .iter()
                .all(|r| (10.0..120.0).contains(&r.value)),
            "{readings:?}"
        );
    }

    #[test]
    fn plausible_temperatures_are_above_freezing_and_below_125() {
        for (celsius, plausible) in [
            (-273.15, false),
            (-5.0, false),
            (0.0, false),
            (0.001, true),
            (45.0, true),
            (124.9, true),
            (125.0, false),
            (127.0, false),
        ] {
            assert_eq!(plausible_celsius(celsius), plausible, "{celsius} °C");
        }
    }

    #[test]
    fn sensors_without_a_real_reading_are_left_out() {
        // Like a virtual machine: NVMe drives reading 0 K or 0 °C, a Wi-Fi card reading 0 K;
        // and firmware reporting 127 °C for a package sensor it does not have.
        let base = temp_root("implausible");
        hwmon(
            &base,
            0,
            "coretemp",
            &[
                (1, Some("Package id 0"), 127_000),
                (2, Some("Core 0"), 45_000),
                (3, Some("Core 1"), 0),
                (4, Some("Core 2"), 47_000),
            ],
        );
        hwmon(&base, 1, "nvme", &[(1, None, -273_150)]);
        hwmon(&base, 2, "nvme", &[(1, None, 0)]);
        hwmon(&base, 3, "nvme", &[(1, None, 38_850)]);
        hwmon(&base, 4, "iwlwifi_1", &[(1, None, -273_150)]);
        let root = Root::new(&base);

        let cpu = discover_cpu_sensors(&root).unwrap();
        assert!(cpu.packages.is_empty(), "{cpu:?}");
        assert_eq!(cpu.cores.len(), 2, "{cpu:?}");

        let list = discover_sensor_list(&root).unwrap();
        let labels: Vec<&str> = list.iter().map(|s| s.label.as_str()).collect();
        assert_eq!(labels, ["CPU cores (average)", "SSD NVMe"]);
        assert!(list[1].inputs[0].starts_with("sys/class/hwmon/hwmon3"));

        let mut average = SensorsSampler::new(root.clone(), TemperatureSource::CpuAverage);
        assert_eq!(average.sample(Instant::now()).cpu_temp, Some(46.0));
        let mut package = SensorsSampler::new(root, TemperatureSource::CpuPackage);
        assert_eq!(package.sample(Instant::now()).cpu_temp, None);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_sensor_that_stops_reporting_is_dropped() {
        let base = temp_root("turns-implausible");
        hwmon(&base, 0, "coretemp", &[(1, Some("Package id 0"), 50_000)]);
        hwmon(&base, 1, "nvme", &[(1, None, 40_000)]);
        hwmon(&base, 2, "iwlwifi_1", &[(1, None, 44_000)]);
        let root = Root::new(&base);

        let mut list = SensorList::new(root.clone());
        let labels = |readings: Vec<SensorReading>| -> Vec<String> {
            readings.into_iter().map(|r| r.label).collect()
        };
        assert_eq!(
            labels(list.read()),
            ["CPU package", "SSD NVMe", "Wi-Fi card"]
        );
        let mut sampler = SensorsSampler::new(root, TemperatureSource::CpuPackage);
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, Some(50.0));

        // The drive and the package sensor start reading 0 K: both disappear, rather than
        // showing -273 °C.
        let hwmon_dir = base.join("sys/class/hwmon");
        fs::write(hwmon_dir.join("hwmon1/temp1_input"), "-273150\n").unwrap();
        fs::write(hwmon_dir.join("hwmon0/temp1_input"), "-273150\n").unwrap();
        assert_eq!(labels(list.read()), ["Wi-Fi card"]);
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, None);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn desktop_board_lists_only_fans_in_use() {
        // A typical desktop: a Super I/O chip (nct6775) with seven fan headers, three used,
        // one labeled by the firmware but stopped (fan-stop at idle).
        let base = temp_root("desktop-fans");
        hwmon(&base, 0, "k10temp", &[(1, Some("Tctl"), 50_000)]);
        hwmon(&base, 1, "nct6775", &[]);
        let board = base.join("sys/class/hwmon/hwmon1");
        for (channel, rpm) in [
            (1, 1210),
            (2, 0),
            (3, 850),
            (4, 0),
            (5, 0),
            (6, 640),
            (7, 0),
        ] {
            fs::write(
                board.join(format!("fan{channel}_input")),
                format!("{rpm}\n"),
            )
            .unwrap();
        }
        hwmon(&base, 2, "it87", &[]);
        let second = base.join("sys/class/hwmon/hwmon2");
        fs::write(second.join("fan1_input"), "0\n").unwrap();
        fs::write(second.join("fan1_label"), "Pump\n").unwrap();

        let fans: Vec<(String, PathBuf)> = discover_sensor_list(&Root::new(&base))
            .unwrap()
            .into_iter()
            .filter(|s| s.kind == SensorKind::Fan)
            .map(|s| (s.label, s.inputs[0].clone()))
            .collect();
        assert_eq!(
            fans.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(),
            ["Fan 1", "Fan 2", "Fan 3", "Pump"],
            "{fans:?}"
        );
        assert!(fans[0].1.ends_with("hwmon1/fan1_input"));
        assert!(fans[2].1.ends_with("hwmon1/fan6_input"));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn numbers_unlabeled_fans_when_there_are_several() {
        let base = temp_root("fan-numbers");
        hwmon(&base, 0, "nct6775", &[]);
        let board = base.join("sys/class/hwmon/hwmon0");
        for (channel, rpm) in [(1, 1000), (2, 900)] {
            fs::write(
                board.join(format!("fan{channel}_input")),
                format!("{rpm}\n"),
            )
            .unwrap();
        }
        let labels: Vec<String> = discover_sensor_list(&Root::new(&base))
            .unwrap()
            .into_iter()
            .map(|s| s.label)
            .collect();
        assert_eq!(labels, ["Fan 1", "Fan 2"]);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn sata_ssds_are_listed_and_hard_disks_left_alone() {
        let base = temp_root("drivetemp");
        for (n, block, rotational) in [(3, "sda", "0"), (4, "sdb", "1")] {
            hwmon(&base, n, "drivetemp", &[(1, None, 33_000)]);
            let scsi = base.join(format!("sys/class/scsi_device/{n}:0:0:0/device"));
            fs::create_dir_all(scsi.join(format!("block/{block}/queue"))).unwrap();
            fs::write(
                scsi.join(format!("block/{block}/queue/rotational")),
                rotational,
            )
            .unwrap();
            std::os::unix::fs::symlink(
                format!("../../scsi_device/{n}:0:0:0/device"),
                base.join(format!("sys/class/hwmon/hwmon{n}/device")),
            )
            .unwrap();
        }
        let labels: Vec<String> = discover_sensor_list(&Root::new(&base))
            .unwrap()
            .into_iter()
            .map(|s| s.label)
            .collect();
        assert_eq!(labels, ["SSD sda"]);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_laptop_fan_standing_still_is_listed() {
        // The reference ThinkPad at idle: its one fan stops (0 RPM) and has no label.
        let base = temp_root("laptop-fan");
        hwmon(&base, 0, "thinkpad", &[]);
        fs::write(base.join("sys/class/hwmon/hwmon0/fan1_input"), "0\n").unwrap();
        let mut list = SensorList::new(Root::new(&base));
        let readings = list.read();
        assert_eq!(readings.len(), 1);
        assert_eq!(
            (readings[0].label.as_str(), readings[0].value),
            ("Fan", 0.0)
        );
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn rediscovery_picks_up_a_fan_that_started() {
        let base = temp_root("rediscover");
        hwmon(&base, 0, "nct6775", &[]);
        for channel in 2..=3 {
            fs::write(
                base.join(format!("sys/class/hwmon/hwmon0/fan{channel}_input")),
                "0\n",
            )
            .unwrap();
        }
        let fan = base.join("sys/class/hwmon/hwmon0/fan1_input");
        fs::write(&fan, "0\n").unwrap();
        let mut list = SensorList::new(Root::new(&base));
        assert_eq!(list.read(), Vec::new());
        fs::write(&fan, "700\n").unwrap();
        // Still the old list until the dropdown opens again.
        assert_eq!(list.read(), Vec::new());
        list.rediscover();
        let readings = list.read();
        assert_eq!(readings.len(), 1);
        assert!((readings[0].value - 700.0).abs() < f32::EPSILON);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn names_drives_from_their_device_link() {
        let base = temp_root("nvme");
        hwmon(&base, 2, "nvme", &[(1, Some("Composite"), 35_000)]);
        fs::create_dir_all(base.join("sys/class/nvme/nvme1")).unwrap();
        std::os::unix::fs::symlink(
            "../../nvme/nvme1",
            base.join("sys/class/hwmon/hwmon2/device"),
        )
        .unwrap();
        let specs = discover_sensor_list(&Root::new(&base)).unwrap();
        assert_eq!(specs[0].label, "SSD nvme1");
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn live_sensor_list_reads() {
        // Whatever the machine has, reading must not panic and values must be finite.
        let mut list = SensorList::new(Root::default());
        assert!(list.read().iter().all(|r| r.value.is_finite()));
    }

    #[test]
    fn no_supported_sensor_means_null() {
        let base = temp_root("none");
        hwmon(&base, 0, "acpitz", &[(1, None, 30_000)]);
        let mut sampler = SensorsSampler::new(Root::new(&base), TemperatureSource::CpuAverage);
        assert_eq!(sampler.sample(Instant::now()).cpu_temp, None);
        fs::remove_dir_all(&base).unwrap();
    }
}

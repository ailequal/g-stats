//! Owns every reader and assembles one [`Sample`] per tick according to the configuration.
//!
//! A module is read when its widget is in the top bar, or while the dropdown is open
//! (detail mode), since the dropdown has a section for every module. Rate-based readers
//! (CPU, network) forget their baseline while they are not read, so their first value
//! after a pause is not an average over the whole pause. Dropdown-only data ([`Detail`]) is
//! collected only in detail mode.

use std::time::{Duration, Instant};

use g_stats_core::Root;
use g_stats_core::cpu::{CpuSampler, Grouping};
use g_stats_core::memory::MemorySampler;
use g_stats_core::network::{
    InterfaceChoice, NetworkSampler, interface_addresses, wireless_level_dbm,
};
use g_stats_core::processes::ProcessScanner;
use g_stats_core::sensors::{SensorList, SensorsSampler};
use g_stats_core::system;
use g_stats_protocol::{
    Config, CpuDetail, CpuSample, Detail, MemoryDetail, NetworkDetail, NetworkSample, Processes,
    Sample, WidgetKind,
};

/// Rates measured over a shorter window than this are mostly noise (kernel counters tick
/// at 100 Hz). An extra tick that comes this soon after the previous one, such as the
/// immediate one sent when the dropdown opens, reuses the previous rate values instead.
const MIN_RATE_WINDOW: Duration = Duration::from_millis(200);

/// How often the process lists are refreshed while the dropdown is open. A scan reads two
/// files per process (~800 on a desktop) and is by far the most expensive reader, while the
/// lists do not need to change every second (and are easier to read when they do not).
const PROCESS_SCAN_INTERVAL: Duration = Duration::from_secs(3);

/// The first scan after opening only sets the CPU baseline (the CPU list is empty), so the
/// second one comes sooner and the CPU list appears about a second after opening.
const BASELINE_RESCAN_INTERVAL: Duration = Duration::from_secs(1);

/// Rows in each of the dropdown's top-process tables. The dropdown is the same for every
/// configuration, so this is fixed: enough to see what matters, short enough for the whole
/// dropdown, battery included, to fit a 1080p screen without scrolling.
pub const TOP_PROCESSES: usize = 4;

#[derive(Debug)]
pub struct Sampler {
    seq: u32,
    root: Root,
    buf: String,
    cpu: CpuSampler,
    memory: MemorySampler,
    network: NetworkSampler,
    sensors: SensorsSampler,
    sensor_list: SensorList,
    /// Top processes, grouped by name.
    processes: ProcessScanner,
    /// Widgets shown in the top bar.
    panel: Vec<WidgetKind>,
    /// Detail readers run only while the dropdown is open.
    detail: bool,
    last_rate_read: Option<Instant>,
    last_cpu: Option<CpuSample>,
    last_network: Option<NetworkSample>,
    last_processes: Option<Processes>,
    last_process_scan: Option<Instant>,
}

impl Sampler {
    pub fn new(root: &Root, config: &Config) -> Self {
        let page_size = rustix::param::page_size() as u64;
        let mut sampler = Self {
            seq: 0,
            root: root.clone(),
            buf: String::with_capacity(256),
            cpu: CpuSampler::new(root.clone(), Grouping::PerCore),
            memory: MemorySampler::new(root.clone()),
            network: NetworkSampler::new(root.clone(), InterfaceChoice::Auto),
            sensors: SensorsSampler::new(root.clone(), config.sensors.source),
            sensor_list: SensorList::new(root.clone()),
            processes: ProcessScanner::new(root.clone(), page_size),
            panel: Vec::new(),
            detail: false,
            last_rate_read: None,
            last_cpu: None,
            last_network: None,
            last_processes: None,
            last_process_scan: None,
        };
        sampler.configure(config);
        sampler
    }

    pub fn configure(&mut self, config: &Config) {
        self.panel.clone_from(&config.panel.widgets);
        self.cpu
            .set_grouping(match (config.cpu.per_core, config.cpu.merge_smt) {
                (false, _) => Grouping::Single,
                (true, true) => Grouping::PerCore,
                (true, false) => Grouping::PerLogical,
            });
        self.network
            .set_choice(InterfaceChoice::from_config(&config.network.interface));
        self.sensors.set_source(config.sensors.source);
    }

    pub fn set_detail(&mut self, enabled: bool) {
        if enabled && !self.detail {
            // The dropdown opens: rebuild the sensor list (fans that started spinning, drives
            // that appeared since last time).
            self.sensor_list.rediscover();
        }
        if !enabled {
            // Next time the dropdown opens, start from a fresh baseline.
            self.processes.reset();
            self.last_processes = None;
            self.last_process_scan = None;
        }
        self.detail = enabled;
    }

    pub fn detail(&self) -> bool {
        self.detail
    }

    fn wants(&self, kind: WidgetKind) -> bool {
        self.detail || self.panel.contains(&kind)
    }

    /// Reads every needed source. Readers that fail log to stderr and report `null`.
    pub fn sample(&mut self) -> Sample {
        self.sample_at(Instant::now())
    }

    fn sample_at(&mut self, now: Instant) -> Sample {
        let fresh = self
            .last_rate_read
            .is_none_or(|t| now.duration_since(t) >= MIN_RATE_WINDOW);
        if fresh {
            self.last_rate_read = Some(now);
            self.last_cpu = if self.wants(WidgetKind::Cpu) {
                log_err("cpu", self.cpu.sample()).flatten()
            } else {
                self.cpu.reset();
                None
            };
            self.last_network = if self.wants(WidgetKind::Network) {
                log_err("network", self.network.sample(now)).flatten()
            } else {
                self.network.reset();
                None
            };
        }

        let memory = if self.wants(WidgetKind::Memory) {
            log_err("memory", self.memory.sample()).flatten()
        } else {
            None
        };
        let sensors = self
            .wants(WidgetKind::Sensors)
            .then(|| self.sensors.sample(now));
        let detail = self.detail.then(|| self.read_detail(now));

        let sample = Sample {
            seq: self.seq,
            cpu: self.last_cpu.clone(),
            memory,
            network: self.last_network.clone(),
            sensors,
            detail,
        };
        self.seq = self.seq.wrapping_add(1);
        sample
    }

    /// Collects the dropdown-only data. The process lists are refreshed every
    /// [`PROCESS_SCAN_INTERVAL`] and repeated in between.
    fn read_detail(&mut self, now: Instant) -> Detail {
        let buf = &mut self.buf;
        let cpu = CpuDetail {
            frequency_mhz: system::mean_frequency_mhz(&self.root, buf),
            load: system::load_average(&self.root, buf),
            uptime_s: system::uptime(&self.root, buf),
        };
        let memory = MemoryDetail {
            pressure: system::memory_pressure(&self.root, buf),
        };

        let network = match self.network.interface() {
            Some(name) => {
                let (ipv4, ipv6) = interface_addresses(name);
                let signal_dbm = self
                    .root
                    .read_into("proc/net/wireless", buf)
                    .ok()
                    .and_then(|()| wireless_level_dbm(buf, name));
                let totals = self.network.totals();
                NetworkDetail {
                    ipv4,
                    ipv6,
                    signal_dbm,
                    rx_total: totals.map(|t| t.0),
                    tx_total: totals.map(|t| t.1),
                }
            }
            None => NetworkDetail::default(),
        };

        let interval = if self
            .last_processes
            .as_ref()
            .is_some_and(|p| p.by_cpu.is_empty())
        {
            BASELINE_RESCAN_INTERVAL
        } else {
            PROCESS_SCAN_INTERVAL
        };
        let scan_due = self
            .last_process_scan
            .is_none_or(|t| now.duration_since(t) >= interval);
        if scan_due {
            self.last_process_scan = Some(now);
            // Without a CPU reading the CPU shares cannot be computed: wait a tick.
            self.last_processes = self
                .cpu
                .total_ticks()
                .map(|total| self.processes.scan(total, TOP_PROCESSES));
        }

        Detail {
            cpu,
            memory,
            network,
            sensors: self.sensor_list.read(),
            processes: self.last_processes.clone(),
        }
    }
}

fn log_err<T>(what: &str, result: std::io::Result<T>) -> Option<T> {
    result
        .map_err(|err| eprintln!("g-stats-daemon: {what}: {err}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../core/tests/fixtures/intel-laptop"
    );

    fn config(widgets: &[WidgetKind]) -> Config {
        let mut config = Config::default();
        config.panel.widgets = widgets.to_vec();
        config
    }

    #[test]
    fn first_tick_has_instant_values_and_later_ticks_add_rates() {
        let mut sampler = Sampler::new(&Root::new(FIXTURE), &Config::default());
        let t0 = Instant::now();

        let first = sampler.sample_at(t0);
        assert_eq!(first.seq, 0);
        assert!(
            first.cpu.is_none() && first.network.is_none(),
            "rates need a baseline"
        );
        assert!(first.memory.is_some());
        assert!(first.sensors.and_then(|s| s.cpu_temp).is_some());

        let second = sampler.sample_at(t0 + Duration::from_secs(1));
        assert_eq!(second.seq, 1);
        assert_eq!(second.cpu.map(|c| c.cores.len()), Some(4));
        // The fixture does not change, so the measured rate is zero on the default route.
        let network = second.network.unwrap();
        assert_eq!(network.interface.as_deref(), Some("wlp61s0"));
        assert_eq!((network.rx_rate, network.tx_rate), (0, 0));
    }

    #[test]
    fn hidden_widgets_are_only_read_in_detail_mode() {
        let mut sampler = Sampler::new(&Root::new(FIXTURE), &config(&[WidgetKind::Cpu]));
        let t0 = Instant::now();
        let sample = sampler.sample_at(t0);
        assert!(sample.memory.is_none() && sample.sensors.is_none());

        sampler.set_detail(true);
        let sample = sampler.sample_at(t0 + Duration::from_secs(1));
        assert!(sample.memory.is_some() && sample.sensors.is_some());
    }

    #[test]
    fn detail_is_only_collected_while_the_dropdown_is_open() {
        let mut sampler = Sampler::new(&Root::new(FIXTURE), &Config::default());
        let t0 = Instant::now();
        assert!(sampler.sample_at(t0).detail.is_none());

        sampler.set_detail(true);
        let detail = sampler
            .sample_at(t0 + Duration::from_secs(1))
            .detail
            .unwrap();
        assert!(detail.cpu.load.is_some() && detail.cpu.uptime_s.is_some());
        assert!(detail.memory.pressure.is_some());
        assert_eq!(detail.network.signal_dbm, Some(-52));
        assert!(detail.network.rx_total.is_some());
        assert_eq!(detail.sensors.len(), 6);
        // The fixture has no process directories: empty lists, not an error.
        let processes = detail.processes.unwrap();
        assert!(processes.by_cpu.is_empty() && processes.by_memory.is_empty());

        sampler.set_detail(false);
        assert!(
            sampler
                .sample_at(t0 + Duration::from_secs(2))
                .detail
                .is_none()
        );
    }

    #[test]
    fn rescans_after_one_second_for_the_cpu_baseline_then_every_three() {
        let base = std::env::temp_dir().join(format!("g-stats-sampler-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("proc/42")).unwrap();
        // Machine-wide CPU time advances 100 ticks per step; the process uses part of it.
        let write_proc = |step: u64, ticks: u64| {
            let total = step * 100;
            let stat = format!("cpu  {total} 0 0 {total}\ncpu0 {total} 0 0 {total}\n");
            std::fs::write(base.join("proc/stat"), stat).unwrap();
            let pid_stat =
                format!("42 (worker) S 1 1 1 0 -1 0 0 0 0 0 {ticks} 0 0 0 20 0 1 0 7 0 0\n");
            std::fs::write(base.join("proc/42/stat"), pid_stat).unwrap();
            std::fs::write(base.join("proc/42/statm"), "100 50 10 1 0 1 0\n").unwrap();
        };
        write_proc(0, 10);

        let mut sampler = Sampler::new(&Root::new(&base), &config(&[WidgetKind::Cpu]));
        let t0 = Instant::now();
        sampler.sample_at(t0); // CPU baseline
        sampler.set_detail(true);
        let at = |secs: f32| t0 + Duration::from_secs_f32(secs);
        let processes = |s: Sample| s.detail.unwrap().processes.unwrap();

        // Opening: first scan sets the baseline, so the CPU list is empty.
        write_proc(1, 10);
        assert_eq!(processes(sampler.sample_at(at(1.0))).by_cpu.len(), 0);
        // One second later the second scan fills it.
        write_proc(2, 20);
        assert_eq!(processes(sampler.sample_at(at(2.0))).by_cpu.len(), 1);
        // From then on, every three seconds: the next two ticks repeat the same lists.
        write_proc(3, 90);
        let repeated = processes(sampler.sample_at(at(3.0)));
        assert_eq!(repeated, processes(sampler.sample_at(at(4.0))));
        assert_ne!(repeated, processes(sampler.sample_at(at(5.0))));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn process_tables_have_a_fixed_size_grouped_by_name() {
        let mut sampler = Sampler::new(&Root::new(FIXTURE), &Config::default());
        sampler.set_detail(true);
        let t0 = Instant::now();
        sampler.sample_at(t0);
        let detail = sampler
            .sample_at(t0 + Duration::from_secs(1))
            .detail
            .unwrap();
        let processes = detail
            .processes
            .expect("the scan always runs in detail mode");
        assert!(processes.by_memory.len() <= TOP_PROCESSES);
    }

    #[test]
    fn ticks_closer_than_the_minimum_window_reuse_rates() {
        let mut sampler = Sampler::new(&Root::new(FIXTURE), &Config::default());
        let t0 = Instant::now();
        sampler.sample_at(t0);
        let full = sampler.sample_at(t0 + Duration::from_secs(1));
        let quick = sampler.sample_at(t0 + Duration::from_millis(1050));
        assert_eq!(full.cpu, quick.cpu);
        assert_eq!(full.network, quick.network);
    }
}

//! CPU utilization from `/proc/stat`, with SMT-aware per-core grouping from
//! `/sys/devices/system/cpu/cpu*/topology/thread_siblings_list`.

use std::io;

use g_stats_protocol::CpuSample;

use crate::Root;

/// Cumulative time counters of one `cpu` line of `/proc/stat`, in clock ticks.
///
/// `guest` and `guest_nice` are deliberately ignored: the kernel already includes them in
/// `user` and `nice`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub user: u64,
    pub nice: u64,
    pub system: u64,
    pub idle: u64,
    pub iowait: u64,
    pub irq: u64,
    pub softirq: u64,
    pub steal: u64,
}

impl CpuTimes {
    /// Parses the numeric fields that follow the `cpu`/`cpuN` label.
    fn parse<'a>(mut fields: impl Iterator<Item = &'a str>) -> Option<Self> {
        let mut next = || fields.next().and_then(|f| f.parse::<u64>().ok());
        let user = next()?;
        let nice = next()?;
        let system = next()?;
        let idle = next()?;
        // Fields added by later kernels (2.5.41+, 2.6.0+, 2.6.11+); default to 0.
        let iowait = next().unwrap_or(0);
        let irq = next().unwrap_or(0);
        let softirq = next().unwrap_or(0);
        let steal = next().unwrap_or(0);
        Some(Self {
            user,
            nice,
            system,
            idle,
            iowait,
            irq,
            softirq,
            steal,
        })
    }

    fn saturating_sub(self, prev: Self) -> Self {
        Self {
            user: self.user.saturating_sub(prev.user),
            nice: self.nice.saturating_sub(prev.nice),
            system: self.system.saturating_sub(prev.system),
            idle: self.idle.saturating_sub(prev.idle),
            iowait: self.iowait.saturating_sub(prev.iowait),
            irq: self.irq.saturating_sub(prev.irq),
            softirq: self.softirq.saturating_sub(prev.softirq),
            steal: self.steal.saturating_sub(prev.steal),
        }
    }

    fn add(self, other: Self) -> Self {
        Self {
            user: self.user + other.user,
            nice: self.nice + other.nice,
            system: self.system + other.system,
            idle: self.idle + other.idle,
            iowait: self.iowait + other.iowait,
            irq: self.irq + other.irq,
            softirq: self.softirq + other.softirq,
            steal: self.steal + other.steal,
        }
    }

    /// Time spent doing work (everything except idle and iowait).
    #[must_use]
    pub fn busy(&self) -> u64 {
        self.user + self.nice + self.system + self.irq + self.softirq + self.steal
    }

    #[must_use]
    pub fn total(&self) -> u64 {
        self.busy() + self.idle + self.iowait
    }

    /// Busy fraction of a delta (`self` must already be `current - previous`).
    fn usage(&self) -> f32 {
        ratio(self.busy(), self.total())
    }
}

fn ratio(part: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (part as f64 / total as f64) as f32
    }
}

/// Parsed CPU lines of `/proc/stat`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProcStat {
    /// The aggregate `cpu` line.
    pub total: CpuTimes,
    /// The `cpuN` lines as `(N, times)`, in file order. Offline CPUs are absent.
    pub cpus: Vec<(u32, CpuTimes)>,
}

/// Parses `/proc/stat` into `out`, reusing its allocation.
///
/// Returns `false` if the aggregate `cpu` line is missing or malformed.
pub fn parse_proc_stat(text: &str, out: &mut ProcStat) -> bool {
    out.cpus.clear();
    let mut found_total = false;
    for line in text.lines() {
        let mut fields = line.split_ascii_whitespace();
        let Some(label) = fields.next() else { continue };
        let Some(suffix) = label.strip_prefix("cpu") else {
            // The cpu lines come first; stop at the first other line.
            if found_total {
                break;
            }
            continue;
        };
        let Some(times) = CpuTimes::parse(fields) else {
            continue;
        };
        if suffix.is_empty() {
            out.total = times;
            found_total = true;
        } else if let Ok(id) = suffix.parse::<u32>() {
            out.cpus.push((id, times));
        }
    }
    found_total
}

/// Parses a kernel CPU list such as `0,4` or `0-3,8-11`.
#[must_use]
pub fn parse_cpu_list(text: &str) -> Vec<u32> {
    let mut ids = Vec::new();
    for part in text.trim().split(',').filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((start, end)) => {
                if let (Ok(start), Ok(end)) = (start.parse::<u32>(), end.parse::<u32>()) {
                    ids.extend(start..=end);
                }
            }
            None => {
                if let Ok(id) = part.parse() {
                    ids.push(id);
                }
            }
        }
    }
    ids
}

/// How logical CPUs are combined into bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grouping {
    /// One bar for the whole CPU.
    Single,
    /// One bar per logical CPU.
    PerLogical,
    /// One bar per physical core: SMT siblings are merged.
    PerCore,
}

/// Groups CPU ids into bars, returning indexes into `cpu_ids`.
///
/// For [`Grouping::PerCore`] the siblings come from `thread_siblings_list`. Note that
/// on Linux siblings are usually *not* adjacent ids (on a 4-core/8-thread Intel CPU,
/// `cpu0` pairs with `cpu4`). A CPU whose topology cannot be read gets its own bar.
#[must_use]
pub fn group_cpus(root: &Root, cpu_ids: &[u32], grouping: Grouping) -> Vec<Vec<usize>> {
    match grouping {
        Grouping::Single => vec![(0..cpu_ids.len()).collect()],
        Grouping::PerLogical => (0..cpu_ids.len()).map(|i| vec![i]).collect(),
        Grouping::PerCore => {
            // Key each CPU by the lowest id among its siblings.
            let mut groups: Vec<(u32, Vec<usize>)> = Vec::new();
            for (index, &id) in cpu_ids.iter().enumerate() {
                let path = format!("sys/devices/system/cpu/cpu{id}/topology/thread_siblings_list");
                let key = root
                    .read_trimmed(path)
                    .ok()
                    .and_then(|list| parse_cpu_list(&list).into_iter().min())
                    .unwrap_or(id);
                match groups.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, members)) => members.push(index),
                    None => groups.push((key, vec![index])),
                }
            }
            groups.sort_by_key(|(key, _)| *key);
            groups.into_iter().map(|(_, members)| members).collect()
        }
    }
}

/// Computes a [`CpuSample`] from two consecutive snapshots.
///
/// `groups` must index into both `prev.cpus` and `cur.cpus`; the caller guarantees the two
/// snapshots list the same CPUs.
#[must_use]
pub fn compute_sample(prev: &ProcStat, cur: &ProcStat, groups: &[Vec<usize>]) -> CpuSample {
    let delta = cur.total.saturating_sub(prev.total);
    let total = delta.total();
    let cores = groups
        .iter()
        .map(|members| {
            members
                .iter()
                .map(|&i| cur.cpus[i].1.saturating_sub(prev.cpus[i].1))
                .fold(CpuTimes::default(), CpuTimes::add)
                .usage()
        })
        .collect();
    CpuSample {
        usage: delta.usage(),
        user: ratio(delta.user + delta.nice, total),
        system: ratio(delta.system + delta.irq + delta.softirq, total),
        iowait: ratio(delta.iowait, total),
        cores,
    }
}

/// Stateful CPU sampler: call [`CpuSampler::sample`] once per tick.
#[derive(Debug)]
pub struct CpuSampler {
    root: Root,
    grouping: Grouping,
    buf: String,
    prev: ProcStat,
    cur: ProcStat,
    has_prev: bool,
    /// CPU ids the cached `groups` were computed for.
    group_ids: Vec<u32>,
    groups: Vec<Vec<usize>>,
}

impl CpuSampler {
    #[must_use]
    pub fn new(root: Root, grouping: Grouping) -> Self {
        Self {
            root,
            grouping,
            buf: String::with_capacity(4096),
            prev: ProcStat::default(),
            cur: ProcStat::default(),
            has_prev: false,
            group_ids: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// Changes how bars are grouped (takes effect on the next tick).
    pub fn set_grouping(&mut self, grouping: Grouping) {
        if grouping != self.grouping {
            self.grouping = grouping;
            self.group_ids.clear();
        }
    }

    /// Aggregate CPU time of the machine (all CPUs, clock ticks) at the last reading.
    #[must_use]
    pub fn total_ticks(&self) -> Option<u64> {
        self.has_prev.then(|| self.prev.total.total())
    }

    /// Forgets the previous snapshot, e.g. after a suspend, so the next sample does not
    /// average over the whole sleep.
    pub fn reset(&mut self) {
        self.has_prev = false;
    }

    /// Reads `/proc/stat`. Returns `None` on the first call (no baseline yet) or when the
    /// file could not be parsed.
    ///
    /// # Errors
    /// I/O errors from reading `/proc/stat`.
    pub fn sample(&mut self) -> io::Result<Option<CpuSample>> {
        self.root.read_into("proc/stat", &mut self.buf)?;
        if !parse_proc_stat(&self.buf, &mut self.cur) {
            return Ok(None);
        }

        let same_cpus = self.prev.cpus.len() == self.cur.cpus.len()
            && self
                .prev
                .cpus
                .iter()
                .zip(&self.cur.cpus)
                .all(|(a, b)| a.0 == b.0);
        let result = if self.has_prev && same_cpus {
            self.refresh_groups();
            Some(compute_sample(&self.prev, &self.cur, &self.groups))
        } else {
            None
        };

        std::mem::swap(&mut self.prev, &mut self.cur);
        self.has_prev = true;
        Ok(result)
    }

    fn refresh_groups(&mut self) {
        let ids_changed = self.group_ids.len() != self.cur.cpus.len()
            || self
                .group_ids
                .iter()
                .zip(&self.cur.cpus)
                .any(|(a, b)| *a != b.0);
        if ids_changed {
            self.group_ids.clear();
            self.group_ids
                .extend(self.cur.cpus.iter().map(|(id, _)| *id));
            self.groups = group_cpus(&self.root, &self.group_ids, self.grouping);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/intel-laptop");

    fn fixture(path: &str) -> String {
        std::fs::read_to_string(format!("{FIXTURE}/{path}")).unwrap()
    }

    fn parsed(path: &str) -> ProcStat {
        let mut stat = ProcStat::default();
        assert!(parse_proc_stat(&fixture(path), &mut stat));
        stat
    }

    #[test]
    fn parses_real_proc_stat() {
        let stat = parsed("proc/stat");
        assert_eq!(stat.cpus.len(), 8);
        assert_eq!(
            stat.cpus.iter().map(|c| c.0).collect::<Vec<_>>(),
            (0..8).collect::<Vec<_>>()
        );
        assert!(stat.total.total() > 0);
    }

    #[test]
    fn tolerates_old_kernels_and_offline_cpus() {
        let text = "cpu  10 0 10 80\ncpu0 5 0 5 40\ncpu2 5 0 5 40\nintr 1 2 3\n";
        let mut stat = ProcStat::default();
        assert!(parse_proc_stat(text, &mut stat));
        assert_eq!(stat.total.iowait, 0);
        assert_eq!(
            stat.cpus.iter().map(|c| c.0).collect::<Vec<_>>(),
            vec![0, 2]
        );
    }

    #[test]
    fn rejects_garbage() {
        let mut stat = ProcStat::default();
        assert!(!parse_proc_stat("hello\nworld\n", &mut stat));
    }

    #[test]
    fn parses_cpu_lists() {
        assert_eq!(parse_cpu_list("0,4\n"), vec![0, 4]);
        assert_eq!(parse_cpu_list("0-2,8"), vec![0, 1, 2, 8]);
        assert_eq!(parse_cpu_list(""), Vec::<u32>::new());
    }

    #[test]
    fn groups_smt_siblings_by_topology() {
        let root = Root::new(FIXTURE);
        let ids: Vec<u32> = (0..8).collect();
        // On this 4-core/8-thread Intel CPU, cpu N pairs with cpu N+4.
        let groups = group_cpus(&root, &ids, Grouping::PerCore);
        assert_eq!(groups, vec![vec![0, 4], vec![1, 5], vec![2, 6], vec![3, 7]]);
        assert_eq!(group_cpus(&root, &ids, Grouping::PerLogical).len(), 8);
        assert_eq!(
            group_cpus(&root, &ids, Grouping::Single),
            vec![(0..8).collect::<Vec<_>>()]
        );
    }

    #[test]
    fn computes_usage_between_snapshots() {
        let prev = parsed("proc/stat");
        let cur = parsed("proc/stat.next");
        let groups = group_cpus(
            &Root::new(FIXTURE),
            &(0..8).collect::<Vec<_>>(),
            Grouping::PerCore,
        );
        let sample = compute_sample(&prev, &cur, &groups);
        assert_eq!(sample.cores.len(), 4);
        for value in std::iter::once(sample.usage).chain(sample.cores.iter().copied()) {
            assert!((0.0..=1.0).contains(&value), "{value}");
        }
        assert!(sample.user + sample.system <= sample.usage + 1e-6);
    }

    #[test]
    fn computes_exact_fractions() {
        let prev = "cpu  0 0 0 0 0 0 0 0\ncpu0 0 0 0 0 0\ncpu1 0 0 0 0 0\n";
        let cur = "cpu  30 10 20 30 10 0 0 0\ncpu0 30 10 20 30 10\ncpu1 0 0 0 0 0\n";
        let (mut a, mut b) = (ProcStat::default(), ProcStat::default());
        assert!(parse_proc_stat(prev, &mut a) && parse_proc_stat(cur, &mut b));
        let sample = compute_sample(&a, &b, &[vec![0], vec![1]]);
        assert!((sample.usage - 0.6).abs() < 1e-6);
        assert!((sample.user - 0.4).abs() < 1e-6);
        assert!((sample.system - 0.2).abs() < 1e-6);
        assert!((sample.iowait - 0.1).abs() < 1e-6);
        assert!((sample.cores[0] - 0.6).abs() < 1e-6);
        assert!(sample.cores[1].abs() < f32::EPSILON);
    }

    #[test]
    fn counters_going_backwards_do_not_underflow() {
        let (mut a, mut b) = (ProcStat::default(), ProcStat::default());
        assert!(parse_proc_stat(
            "cpu  50 0 50 50\ncpu0 50 0 50 50\n",
            &mut a
        ));
        assert!(parse_proc_stat(
            "cpu  10 0 10 10\ncpu0 10 0 10 10\n",
            &mut b
        ));
        let sample = compute_sample(&a, &b, &[vec![0]]);
        assert!(sample.usage.abs() < f32::EPSILON);
    }

    #[test]
    fn sampler_needs_a_baseline() {
        let mut sampler = CpuSampler::new(Root::new(FIXTURE), Grouping::PerCore);
        assert!(sampler.sample().unwrap().is_none());
        // Same file twice: zero delta, but a valid sample with 4 bars.
        let sample = sampler.sample().unwrap().unwrap();
        assert_eq!(sample.cores.len(), 4);
    }
}

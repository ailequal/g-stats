//! Memory and swap usage from `/proc/meminfo`.
//!
//! "Used" is `MemTotal - MemAvailable`, the definition GNOME System Monitor and `free(1)`
//! use. `MemAvailable` (Linux 3.14+) estimates how much memory can be given to new
//! applications without swapping, counting reclaimable caches as available. See
//! `Documentation/filesystems/proc.rst` in the kernel tree.

use std::io;

use g_stats_protocol::MemorySample;

use crate::Root;

/// The `/proc/meminfo` fields g-stats uses, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MemInfo {
    pub total: u64,
    pub free: u64,
    pub available: Option<u64>,
    pub buffers: u64,
    pub cached: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}

/// Parses `/proc/meminfo`. Returns `None` when `MemTotal` is missing.
///
/// Values in the file are in KiB ("kB" in the file means 1024 bytes).
#[must_use]
pub fn parse_meminfo(text: &str) -> Option<MemInfo> {
    let mut info = MemInfo::default();
    let mut have_total = false;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let field = match key {
            "MemTotal" => {
                have_total = true;
                &mut info.total
            }
            "MemFree" => &mut info.free,
            "MemAvailable" => info.available.insert(0),
            "Buffers" => &mut info.buffers,
            "Cached" => &mut info.cached,
            "SwapTotal" => &mut info.swap_total,
            "SwapFree" => &mut info.swap_free,
            _ => continue,
        };
        let kib = rest
            .split_ascii_whitespace()
            .next()
            .and_then(|v| v.parse::<u64>().ok());
        *field = kib.unwrap_or(0).saturating_mul(1024);
    }
    have_total.then_some(info)
}

impl MemInfo {
    /// Memory available for new work. Kernels older than 3.14 lack `MemAvailable`; there
    /// the classic `free + buffers + cached` approximation is used.
    #[must_use]
    pub fn available(&self) -> u64 {
        self.available
            .unwrap_or(self.free + self.buffers + self.cached)
            .min(self.total)
    }

    #[must_use]
    pub fn to_sample(&self) -> MemorySample {
        let available = self.available();
        MemorySample {
            total: self.total,
            used: self.total - available,
            available,
            swap_total: self.swap_total,
            swap_used: self.swap_total.saturating_sub(self.swap_free),
        }
    }
}

/// Reads `/proc/meminfo` each tick, reusing its buffer.
#[derive(Debug)]
pub struct MemorySampler {
    root: Root,
    buf: String,
}

impl MemorySampler {
    #[must_use]
    pub fn new(root: Root) -> Self {
        Self {
            root,
            buf: String::with_capacity(2048),
        }
    }

    /// # Errors
    /// I/O errors from reading `/proc/meminfo`.
    pub fn sample(&mut self) -> io::Result<Option<MemorySample>> {
        self.root.read_into("proc/meminfo", &mut self.buf)?;
        Ok(parse_meminfo(&self.buf).map(|info| info.to_sample()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/intel-laptop");

    #[test]
    fn parses_real_meminfo() {
        let mut sampler = MemorySampler::new(Root::new(FIXTURE));
        let sample = sampler.sample().unwrap().unwrap();
        // Values from the captured file, converted from KiB.
        assert_eq!(sample.total, 23_820_324 * 1024);
        assert_eq!(sample.available, 10_344_268 * 1024);
        assert_eq!(sample.used, (23_820_324 - 10_344_268) * 1024);
        assert_eq!(sample.swap_total, 8_388_604 * 1024);
        assert_eq!(sample.swap_used, (8_388_604 - 8_388_084) * 1024);
    }

    #[test]
    fn falls_back_without_mem_available() {
        let text = "MemTotal: 1000 kB\nMemFree: 100 kB\nBuffers: 50 kB\nCached: 250 kB\n";
        let sample = parse_meminfo(text).unwrap().to_sample();
        assert_eq!(sample.available, 400 * 1024);
        assert_eq!(sample.used, 600 * 1024);
        assert_eq!(sample.swap_total, 0);
    }

    #[test]
    fn never_reports_more_available_than_total() {
        let text = "MemTotal: 100 kB\nMemAvailable: 150 kB\n";
        let sample = parse_meminfo(text).unwrap().to_sample();
        assert_eq!(sample.used, 0);
    }

    #[test]
    fn rejects_files_without_total() {
        assert_eq!(parse_meminfo("MemFree: 1 kB\n"), None);
        assert_eq!(parse_meminfo(""), None);
    }
}

//! Small system-wide readings shown in the dropdown: load average, uptime, CPU frequency and
//! memory pressure. Each is one tiny file read, done only while the dropdown is open.

use std::fs;

use crate::Root;

/// Parses `/proc/loadavg` (`1.15 2.01 4.10 2/2333 338899`) into the 1, 5 and 15 minute
/// averages.
#[must_use]
pub fn parse_loadavg(text: &str) -> Option<[f32; 3]> {
    let mut fields = text.split_ascii_whitespace().map(str::parse::<f32>);
    Some([
        fields.next()?.ok()?,
        fields.next()?.ok()?,
        fields.next()?.ok()?,
    ])
}

/// Parses `/proc/uptime` (`12345.67 98765.43`) into whole seconds since boot.
#[must_use]
pub fn parse_uptime(text: &str) -> Option<u64> {
    let seconds: f64 = text.split_ascii_whitespace().next()?.parse().ok()?;
    (seconds.is_finite() && seconds >= 0.0).then_some(seconds as u64)
}

/// Parses the `some avg10=` value of a PSI file (`/proc/pressure/memory`): the share of the
/// last 10 seconds, in percent, during which at least one task was stalled on memory.
/// See `Documentation/accounting/psi.rst`.
#[must_use]
pub fn parse_psi_some_avg10(text: &str) -> Option<f32> {
    let line = text.lines().find(|l| l.starts_with("some "))?;
    let value = line
        .split_ascii_whitespace()
        .find_map(|f| f.strip_prefix("avg10="))?;
    value.parse().ok()
}

/// Reads the load average.
#[must_use]
pub fn load_average(root: &Root, buf: &mut String) -> Option<[f32; 3]> {
    root.read_into("proc/loadavg", buf).ok()?;
    parse_loadavg(buf)
}

/// Reads the uptime in seconds.
#[must_use]
pub fn uptime(root: &Root, buf: &mut String) -> Option<u64> {
    root.read_into("proc/uptime", buf).ok()?;
    parse_uptime(buf)
}

/// Reads memory pressure (PSI `some avg10`, percent). `None` on kernels built without PSI.
#[must_use]
pub fn memory_pressure(root: &Root, buf: &mut String) -> Option<f32> {
    root.read_into("proc/pressure/memory", buf).ok()?;
    parse_psi_some_avg10(buf)
}

/// Mean current frequency over all CPUs with cpufreq, in MHz.
///
/// `scaling_cur_freq` is in kHz. Machines without cpufreq (some VMs) return `None`.
#[must_use]
pub fn mean_frequency_mhz(root: &Root, buf: &mut String) -> Option<u32> {
    let entries = fs::read_dir(root.path("sys/devices/system/cpu")).ok()?;
    let (mut sum_khz, mut count) = (0u64, 0u64);
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_prefix("cpu")) else {
            continue;
        };
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let path = format!("sys/devices/system/cpu/cpu{id}/cpufreq/scaling_cur_freq");
        if root.read_into(path, buf).is_ok() {
            if let Ok(khz) = buf.trim().parse::<u64>() {
                sum_khz += khz;
                count += 1;
            }
        }
    }
    (count > 0).then(|| (sum_khz / count / 1000) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/intel-laptop");

    #[test]
    fn parses_loadavg_and_uptime() {
        assert_eq!(
            parse_loadavg("1.15 2.01 4.10 2/2333 338899\n"),
            Some([1.15, 2.01, 4.10])
        );
        assert_eq!(parse_loadavg("1.0 2.0\n"), None);
        assert_eq!(parse_uptime("12345.67 98765.43\n"), Some(12345));
        assert_eq!(parse_uptime("nan 1\n"), None);
    }

    #[test]
    fn parses_psi() {
        let text = "some avg10=1.53 avg60=0.40 avg300=0.10 total=9339463\n\
                    full avg10=0.20 avg60=0.00 avg300=0.00 total=7396893\n";
        assert_eq!(parse_psi_some_avg10(text), Some(1.53));
        assert_eq!(parse_psi_some_avg10("full avg10=1.00\n"), None);
    }

    #[test]
    fn reads_fixture_values() {
        let root = Root::new(FIXTURE);
        let mut buf = String::new();
        assert!(load_average(&root, &mut buf).is_some());
        assert!(uptime(&root, &mut buf).is_some_and(|s| s > 0));
        assert!(memory_pressure(&root, &mut buf).is_some());
        let mhz = mean_frequency_mhz(&root, &mut buf).unwrap();
        assert!((400..=6000).contains(&mhz), "{mhz}");
    }
}

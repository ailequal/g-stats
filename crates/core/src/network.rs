//! Network throughput of one interface, from `/proc/net/dev`.
//!
//! In `auto` mode the interface is the one holding the default route: the IPv4 default
//! route with the lowest metric from `/proc/net/route`, falling back to the IPv6 one from
//! `/proc/net/ipv6_route`. This follows Wi-Fi ↔ Ethernet switches and full-tunnel VPNs
//! without any interface-name heuristics. The routing table is re-read every
//! [`ROUTE_RECHECK`], not every tick.

use std::io;
use std::time::{Duration, Instant};

use g_stats_protocol::NetworkSample;

use crate::Root;

/// How often the default route is looked up again in `auto` mode.
pub const ROUTE_RECHECK: Duration = Duration::from_secs(3);

/// `RTF_UP` from `<linux/route.h>`: the route is usable.
const RTF_UP: u32 = 0x0001;
/// `RTF_REJECT` from `<linux/route.h>`: an "unreachable" route (IPv6 tables list some on `lo`).
const RTF_REJECT: u32 = 0x0200;

/// Finds the interface of the IPv4 default route with the lowest metric.
///
/// `/proc/net/route` columns: `Iface Destination Gateway Flags RefCnt Use Metric Mask ...`,
/// addresses and flags in hexadecimal.
#[must_use]
pub fn default_route_ipv4(text: &str) -> Option<&str> {
    let mut best: Option<(&str, u32)> = None;
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split_ascii_whitespace().collect();
        let [
            iface,
            destination,
            _gateway,
            flags,
            _refcnt,
            _use,
            metric,
            mask,
            ..,
        ] = fields[..]
        else {
            continue;
        };
        let (Ok(flags), Ok(metric)) = (u32::from_str_radix(flags, 16), metric.parse::<u32>())
        else {
            continue;
        };
        let is_default = destination == "00000000" && mask == "00000000";
        let usable = is_default && flags & RTF_UP != 0 && flags & RTF_REJECT == 0;
        if usable && best.is_none_or(|(_, m)| metric < m) {
            best = Some((iface, metric));
        }
    }
    best.map(|(iface, _)| iface)
}

/// Finds the interface of the IPv6 default route (`::/0`) with the lowest metric.
///
/// `/proc/net/ipv6_route` columns: destination, prefix length, source, source prefix length,
/// next hop, metric, refcount, use, flags, interface; all hexadecimal except the name.
#[must_use]
pub fn default_route_ipv6(text: &str) -> Option<&str> {
    let mut best: Option<(&str, u32)> = None;
    for line in text.lines() {
        let fields: Vec<&str> = line.split_ascii_whitespace().collect();
        let [destination, prefix, _, _, _, metric, _, _, flags, iface] = fields[..] else {
            continue;
        };
        let (Ok(metric), Ok(flags)) = (
            u32::from_str_radix(metric, 16),
            u32::from_str_radix(flags, 16),
        ) else {
            continue;
        };
        let is_default = prefix == "00" && destination.bytes().all(|b| b == b'0');
        let usable = is_default && iface != "lo" && flags & RTF_UP != 0 && flags & RTF_REJECT == 0;
        if usable && best.is_none_or(|(_, m)| metric < m) {
            best = Some((iface, metric));
        }
    }
    best.map(|(iface, _)| iface)
}

/// Cumulative byte counters of `name` in `/proc/net/dev`, as `(received, transmitted)`.
///
/// Lines look like `  wlan0: 3219654594 2708778 0 ...`. A long name can run into the
/// first number (`br-a9b9104dac89:1448981`), so the line is split at the colon, not at
/// whitespace. Interface names cannot contain colons.
#[must_use]
pub fn interface_counters(text: &str, name: &str) -> Option<(u64, u64)> {
    text.lines().skip(2).find_map(|line| {
        let (iface, counters) = line.split_once(':')?;
        if iface.trim() != name {
            return None;
        }
        // Receive: bytes packets errs drop fifo frame compressed multicast; then transmit.
        let mut fields = counters.split_ascii_whitespace();
        let rx = fields.next()?.parse().ok()?;
        let tx = fields.nth(7)?.parse().ok()?;
        Some((rx, tx))
    })
}

/// Signal level of `name` in dBm, from `/proc/net/wireless`.
///
/// Lines look like `wlan0: 0000   61.  -49.  -256 ...` (status, link quality, level,
/// noise). Some drivers report the level as an unsigned byte (`207.` for -49 dBm); those
/// values are converted back.
#[must_use]
pub fn wireless_level_dbm(text: &str, name: &str) -> Option<i32> {
    let counters = text.lines().skip(2).find_map(|line| {
        let (iface, rest) = line.split_once(':')?;
        (iface.trim() == name).then_some(rest)
    })?;
    let level: f32 = counters
        .split_ascii_whitespace()
        .nth(2)?
        .trim_end_matches('.')
        .parse()
        .ok()?;
    let level = level.round() as i32;
    Some(if level > 0 { level - 256 } else { level })
}

/// The first IPv4 address and the first global IPv6 address of an interface.
/// Link-local IPv6 addresses (`fe80::/10`) are skipped: they are the same on every network
/// and not useful to show.
#[must_use]
pub fn interface_addresses(name: &str) -> (Option<String>, Option<String>) {
    let Ok(addresses) = if_addrs::get_if_addrs() else {
        return (None, None);
    };
    let mut ipv4 = None;
    let mut ipv6 = None;
    for iface in addresses.into_iter().filter(|i| i.name == name) {
        match iface.ip() {
            std::net::IpAddr::V4(ip) if ipv4.is_none() => ipv4 = Some(ip.to_string()),
            std::net::IpAddr::V6(ip) if ipv6.is_none() && (ip.segments()[0] & 0xffc0) != 0xfe80 => {
                ipv6 = Some(ip.to_string());
            }
            _ => {}
        }
    }
    (ipv4, ipv6)
}

/// Which interface to monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceChoice {
    /// The interface of the default route.
    Auto,
    Named(String),
}

impl InterfaceChoice {
    /// Maps the config value (`"auto"` or a name).
    #[must_use]
    pub fn from_config(value: &str) -> Self {
        match value.trim() {
            "" | "auto" => Self::Auto,
            name => Self::Named(name.to_owned()),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Reading {
    rx: u64,
    tx: u64,
    at: Instant,
}

/// Stateful network sampler: call [`NetworkSampler::sample`] once per tick.
#[derive(Debug)]
pub struct NetworkSampler {
    root: Root,
    choice: InterfaceChoice,
    buf: String,
    interface: Option<String>,
    route_checked: Option<Instant>,
    prev: Option<Reading>,
}

impl NetworkSampler {
    #[must_use]
    pub fn new(root: Root, choice: InterfaceChoice) -> Self {
        Self {
            root,
            choice,
            buf: String::with_capacity(4096),
            interface: None,
            route_checked: None,
            prev: None,
        }
    }

    /// Changes the monitored interface (takes effect on the next tick).
    pub fn set_choice(&mut self, choice: InterfaceChoice) {
        if choice != self.choice {
            self.choice = choice;
            self.route_checked = None;
            self.reset();
        }
    }

    /// The interface currently monitored, if any.
    #[must_use]
    pub fn interface(&self) -> Option<&str> {
        self.interface.as_deref()
    }

    /// Cumulative `(received, transmitted)` bytes of the interface at the last reading:
    /// totals since the interface came up.
    #[must_use]
    pub fn totals(&self) -> Option<(u64, u64)> {
        self.prev.map(|r| (r.rx, r.tx))
    }

    /// Forgets the previous counters so the next rate is not averaged over a long gap.
    pub fn reset(&mut self) {
        self.prev = None;
    }

    /// Reads the counters at time `now` (passed in for testability).
    ///
    /// Returns `None` until a baseline exists for the current interface. With no usable
    /// interface (offline) it returns a sample with `interface: null` and zero rates.
    ///
    /// # Errors
    /// I/O errors from reading `/proc/net/dev`.
    pub fn sample(&mut self, now: Instant) -> io::Result<Option<NetworkSample>> {
        self.refresh_interface(now);
        let Some(name) = self.interface.as_deref() else {
            self.prev = None;
            return Ok(Some(NetworkSample {
                interface: None,
                rx_rate: 0,
                tx_rate: 0,
            }));
        };

        self.root.read_into("proc/net/dev", &mut self.buf)?;
        let Some((rx, tx)) = interface_counters(&self.buf, name) else {
            // The interface disappeared (unplugged, renamed); look it up again next tick.
            self.prev = None;
            self.route_checked = None;
            return Ok(Some(NetworkSample {
                interface: None,
                rx_rate: 0,
                tx_rate: 0,
            }));
        };

        let current = Reading { rx, tx, at: now };
        let result = self.prev.and_then(|prev| {
            let elapsed = now.checked_duration_since(prev.at)?.as_secs_f64();
            if elapsed <= 0.0 {
                return None;
            }
            // Counters reset when an interface is re-created; report 0 for that tick.
            let rate = |cur: u64, old: u64| {
                cur.checked_sub(old)
                    .map_or(0, |delta| (delta as f64 / elapsed).round() as u64)
            };
            Some(NetworkSample {
                interface: Some(name.to_owned()),
                rx_rate: rate(rx, prev.rx),
                tx_rate: rate(tx, prev.tx),
            })
        });
        self.prev = Some(current);
        Ok(result)
    }

    fn refresh_interface(&mut self, now: Instant) {
        let due = self
            .route_checked
            .is_none_or(|t| now.duration_since(t) >= ROUTE_RECHECK);
        if !due {
            return;
        }
        self.route_checked = Some(now);
        let found = match &self.choice {
            InterfaceChoice::Named(name) => Some(name.clone()),
            InterfaceChoice::Auto => self.lookup_default_route(),
        };
        if found != self.interface {
            self.interface = found;
            self.prev = None;
        }
    }

    fn lookup_default_route(&mut self) -> Option<String> {
        if self.root.read_into("proc/net/route", &mut self.buf).is_ok() {
            if let Some(iface) = default_route_ipv4(&self.buf) {
                return Some(iface.to_owned());
            }
        }
        if self
            .root
            .read_into("proc/net/ipv6_route", &mut self.buf)
            .is_ok()
        {
            if let Some(iface) = default_route_ipv6(&self.buf) {
                return Some(iface.to_owned());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/intel-laptop");

    fn fixture(path: &str) -> String {
        std::fs::read_to_string(format!("{FIXTURE}/{path}")).unwrap()
    }

    #[test]
    fn finds_ipv4_default_route() {
        assert_eq!(
            default_route_ipv4(&fixture("proc/net/route")),
            Some("wlp61s0")
        );
    }

    #[test]
    fn prefers_lowest_metric() {
        let text = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
                    wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
                    eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
                    eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(default_route_ipv4(text), Some("eth0"));
    }

    #[test]
    fn ignores_routes_that_are_down() {
        let text = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\n\
                    eth0\t00000000\t0101A8C0\t0002\t0\t0\t100\t00000000\n";
        assert_eq!(default_route_ipv4(text), None);
    }

    #[test]
    fn ipv6_skips_unreachable_loopback_defaults() {
        // The captured table has only `lo` "unreachable" defaults and no real one.
        assert_eq!(default_route_ipv6(&fixture("proc/net/ipv6_route")), None);
        let text = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003 wwan0\n";
        assert_eq!(default_route_ipv6(text), Some("wwan0"));
    }

    #[test]
    fn reads_counters_including_long_names() {
        let text = fixture("proc/net/dev");
        assert_eq!(
            interface_counters(&text, "wlp61s0"),
            Some((3_243_848_616, 138_274_403))
        );
        assert_eq!(interface_counters(&text, "missing0"), None);
        let squashed =
            "h1\nh2\nbr-a9b9104dac89:1448981   19974 0 0 0 0 0 0 65463082 26880 0 16 0 0 0 0\n";
        assert_eq!(
            interface_counters(squashed, "br-a9b9104dac89"),
            Some((1_448_981, 65_463_082))
        );
    }

    #[test]
    fn computes_rates_over_measured_time() {
        let dir = std::env::temp_dir().join(format!("g-stats-net-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("proc/net")).unwrap();
        let write = |rx: u64, tx: u64| {
            let dev = format!("h1\nh2\n  eth9: {rx} 0 0 0 0 0 0 0 {tx} 0 0 0 0 0 0 0\n");
            std::fs::write(dir.join("proc/net/dev"), dev).unwrap();
        };
        let mut sampler =
            NetworkSampler::new(Root::new(&dir), InterfaceChoice::Named("eth9".into()));
        let t0 = Instant::now();

        write(1_000, 500);
        assert_eq!(
            sampler.sample(t0).unwrap(),
            None,
            "first reading is only a baseline"
        );

        write(3_000, 1_500);
        let sample = sampler
            .sample(t0 + Duration::from_secs(2))
            .unwrap()
            .unwrap();
        assert_eq!(sample.interface.as_deref(), Some("eth9"));
        assert_eq!((sample.rx_rate, sample.tx_rate), (1_000, 500));

        write(10, 10); // interface re-created: counters restarted
        let sample = sampler
            .sample(t0 + Duration::from_secs(3))
            .unwrap()
            .unwrap();
        assert_eq!((sample.rx_rate, sample.tx_rate), (0, 0));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reports_offline_without_a_route() {
        let dir = std::env::temp_dir().join(format!("g-stats-offline-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("proc/net")).unwrap();
        std::fs::write(dir.join("proc/net/route"), "Iface\tDestination\n").unwrap();
        let mut sampler = NetworkSampler::new(Root::new(&dir), InterfaceChoice::Auto);
        let sample = sampler.sample(Instant::now()).unwrap().unwrap();
        assert_eq!(
            sample,
            NetworkSample {
                interface: None,
                rx_rate: 0,
                tx_rate: 0
            }
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_wireless_level() {
        assert_eq!(
            wireless_level_dbm(&fixture("proc/net/wireless"), "wlp61s0"),
            Some(-52)
        );
        let unsigned = "h1\nh2\nwlan0: 0000   40.  207.  0 0 0 0 0 0 0\n";
        assert_eq!(wireless_level_dbm(unsigned, "wlan0"), Some(-49));
        assert_eq!(
            wireless_level_dbm(&fixture("proc/net/wireless"), "eth0"),
            None
        );
    }

    #[test]
    fn finds_loopback_addresses_live() {
        let (ipv4, _) = interface_addresses("lo");
        assert_eq!(ipv4.as_deref(), Some("127.0.0.1"));
    }

    #[test]
    fn parses_interface_choice() {
        assert_eq!(InterfaceChoice::from_config("auto"), InterfaceChoice::Auto);
        assert_eq!(InterfaceChoice::from_config(""), InterfaceChoice::Auto);
        assert_eq!(
            InterfaceChoice::from_config("eth0"),
            InterfaceChoice::Named("eth0".into())
        );
    }
}

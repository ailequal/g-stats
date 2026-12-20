//! Top processes by CPU and by memory, from one scan of `/proc`.
//!
//! Per process, two small files are read: `stat` (name, flags, CPU ticks, start time) and
//! `statm` (resident and shared pages). `smaps_rollup` (proportional memory) is deliberately
//! avoided: it walks every memory mapping under the process's mmap lock and is far more
//! expensive. `cmdline` is read only for the few entries that end up in the lists, to improve
//! their names. All of this runs only while the dropdown is open.
//!
//! **Memory** is `resident - shared` pages, the same figure as GNOME System Monitor's
//! "Memory" column. Unlike plain RSS it does not count shared libraries and shared buffers
//! in every process, so it can be summed over a group of processes without wildly
//! overstating the total.
//!
//! **Grouping** (always on) merges processes with the same name, so a browser made of
//! twenty processes shows up once with its total CPU and memory.
//!
//! Field positions follow `proc_pid_stat(5)` and `proc_pid_statm(5)`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use g_stats_protocol::{ProcessUsage, Processes};

use crate::{Root, read_path_into};

/// `PF_KTHREAD` from `<linux/sched.h>`: kernel threads are not shown.
const PF_KTHREAD: u64 = 0x0020_0000;
/// Names are truncated by the kernel to `TASK_COMM_LEN - 1` bytes.
const COMM_MAX: usize = 15;
/// Interpreters whose script name is more telling than their own.
const INTERPRETERS: [&str; 8] = [
    "python", "python3", "node", "gjs", "perl", "ruby", "java", "bash",
];

/// The fields of `/proc/<pid>/stat` g-stats uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcStat<'a> {
    pub comm: &'a str,
    pub flags: u64,
    /// `utime + stime`, in clock ticks.
    pub cpu_ticks: u64,
    /// Start time after boot, in clock ticks; with the pid, identifies a process uniquely.
    pub start_time: u64,
}

/// Parses one `/proc/<pid>/stat` line.
///
/// The name (`comm`) is in parentheses and may itself contain spaces and parentheses, so the
/// line is split at the *last* `)`.
#[must_use]
pub fn parse_pid_stat(text: &str) -> Option<ProcStat<'_>> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    let comm = text.get(open + 1..close)?;
    // Fields after the name, numbered from 3 (state) as in proc_pid_stat(5). Only the
    // fields used are parsed: others can be letters or negative (priority, nice).
    let (mut flags, mut utime, mut stime, mut start_time) = (None, None, None, None);
    for (n, value) in (3..=22).zip(text.get(close + 1..)?.split_ascii_whitespace()) {
        let slot = match n {
            9 => &mut flags,
            14 => &mut utime,
            15 => &mut stime,
            22 => &mut start_time,
            _ => continue,
        };
        *slot = Some(value.parse::<u64>().ok()?);
    }
    Some(ProcStat {
        comm,
        flags: flags?,
        cpu_ticks: utime? + stime?,
        start_time: start_time?,
    })
}

/// Parses `/proc/<pid>/statm` into `resident - shared` pages.
#[must_use]
pub fn parse_statm_private_pages(text: &str) -> Option<u64> {
    let mut fields = text.split_ascii_whitespace().skip(1).map(str::parse::<u64>);
    let resident = fields.next()?.ok()?;
    let shared = fields.next()?.ok()?;
    Some(resident.saturating_sub(shared))
}

/// Picks the best display name from `comm` and the NUL-separated `cmdline`.
///
/// - A truncated `comm` (15 bytes) is completed from the executable name.
/// - For interpreters (`python3 script.py`), the script name is used, unless `allow_script`
///   is false (for a group, one member's script would misname the others).
#[must_use]
pub fn display_name(comm: &str, cmdline: &[u8], allow_script: bool) -> String {
    let mut args = cmdline
        .split(|&b| b == 0)
        .filter(|a| !a.is_empty())
        .map(String::from_utf8_lossy);
    let Some(argv0) = args.next() else {
        return comm.to_owned();
    };
    let exe = basename(&argv0);

    let is_interpreter = INTERPRETERS
        .iter()
        .any(|i| exe == *i || exe.starts_with(&format!("{i}.")));
    if allow_script && is_interpreter {
        if let Some(script) = args.find(|a| !a.starts_with('-')) {
            return basename(&script).to_owned();
        }
    }
    if comm.len() >= COMM_MAX && exe.starts_with(comm) {
        return exe.to_owned();
    }
    comm.to_owned()
}

/// Folder names too generic to name a program, skipped by [`name_from_argv0`].
const GENERIC_DIRS: [&str; 12] = [
    "bin", "sbin", "lib", "lib64", "libexec", "versions", "current", "releases", "app", "share",
    "opt", "usr",
];

/// Derives a readable program name from `argv[0]`:
///
/// - a rewritten argument string (`claude bg-pty-host`) contributes its first word;
/// - an executable whose own file name has no letters (`~/.local/share/claude/versions/2.1.352`)
///   is named after the nearest enclosing folder with a non-generic name (`claude`).
///
/// Returns `None` when nothing better than digits can be found.
#[must_use]
pub fn name_from_argv0(argv0: &str) -> Option<String> {
    let first_word = argv0.split_ascii_whitespace().next()?;
    let has_letters = |s: &str| s.bytes().any(|b| b.is_ascii_alphabetic());
    let name = basename(first_word).trim_end_matches(':');
    if has_letters(name) {
        return Some(name.to_owned());
    }
    first_word
        .rsplit('/')
        .skip(1)
        .find(|dir| has_letters(dir) && !GENERIC_DIRS.contains(dir) && !dir.starts_with('.'))
        .map(str::to_owned)
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[derive(Debug, Clone, Copy)]
struct Seen {
    start_time: u64,
    cpu_ticks: u64,
}

/// One row before ranking: a single process, or a group of processes with the same name.
#[derive(Debug, Clone)]
struct Entry {
    /// The process with the most CPU (then memory) in the group; its `cmdline` names it.
    pid: u32,
    lead_cpu: u64,
    comm: String,
    count: u32,
    cpu_delta: u64,
    memory: u64,
}

/// Scans `/proc` and keeps per-process CPU ticks between scans.
#[derive(Debug)]
pub struct ProcessScanner {
    root: Root,
    page_size: u64,
    buf: String,
    /// `<root>/proc`, and a reusable buffer for `<root>/proc/<pid>/<file>` paths.
    proc_dir: PathBuf,
    path: String,
    prev: HashMap<u32, Seen>,
    next: HashMap<u32, Seen>,
    entries: Vec<Entry>,
    group_index: HashMap<String, usize>,
    prev_total_ticks: Option<u64>,
}

impl ProcessScanner {
    #[must_use]
    pub fn new(root: Root, page_size: u64) -> Self {
        Self {
            proc_dir: root.path("proc"),
            path: String::with_capacity(64),
            root,
            page_size,
            buf: String::with_capacity(512),
            prev: HashMap::new(),
            next: HashMap::new(),
            entries: Vec::new(),
            group_index: HashMap::new(),
            prev_total_ticks: None,
        }
    }

    /// Forgets the previous scan (call when the dropdown closes), so the next CPU figures are
    /// not averaged over the time it was closed.
    pub fn reset(&mut self) {
        self.prev.clear();
        self.prev_total_ticks = None;
    }

    /// Scans all processes.
    ///
    /// `total_ticks` is the aggregate CPU time of the machine (all CPUs, `/proc/stat` `cpu`
    /// line) read at about the same moment; per-process CPU is reported as a fraction of the
    /// whole machine, so the values add up to the total CPU usage. The CPU list is empty on
    /// the first scan (no baseline yet); the memory list is complete right away.
    pub fn scan(&mut self, total_ticks: u64, top: usize) -> Processes {
        self.entries.clear();
        self.group_index.clear();
        self.next.clear();
        let Ok(dir) = fs::read_dir(&self.proc_dir) else {
            return Processes::default();
        };
        for entry in dir.filter_map(Result::ok) {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<u32>().ok())
            else {
                continue;
            };
            self.read_process(pid);
        }
        std::mem::swap(&mut self.prev, &mut self.next);

        let total_delta = self
            .prev_total_ticks
            .map(|prev| total_ticks.saturating_sub(prev));
        self.prev_total_ticks = Some(total_ticks);

        let mut by_cpu = Vec::new();
        if let Some(total) = total_delta.filter(|t| *t > 0) {
            self.entries.sort_unstable_by(|a, b| {
                b.cpu_delta.cmp(&a.cpu_delta).then(b.memory.cmp(&a.memory))
            });
            by_cpu = self
                .entries
                .iter()
                .take(top)
                .map(|e| self.usage(e, total))
                .collect();
        }

        self.entries
            .sort_unstable_by_key(|e| std::cmp::Reverse(e.memory));
        let total = total_delta.unwrap_or(0);
        let by_memory = self
            .entries
            .iter()
            .take(top)
            .map(|e| self.usage(e, total))
            .collect();

        Processes { by_cpu, by_memory }
    }

    /// Reads one process and adds it to `entries`. Processes can exit between listing and
    /// reading, and kernel threads have no memory of their own: both are skipped silently.
    fn read_process(&mut self, pid: u32) {
        if !self.read_pid_file(pid, "stat") {
            return;
        }
        let Some(stat) = parse_pid_stat(&self.buf) else {
            return;
        };
        if stat.flags & PF_KTHREAD != 0 {
            return;
        }
        let seen = Seen {
            start_time: stat.start_time,
            cpu_ticks: stat.cpu_ticks,
        };
        let cpu_delta = match self.prev.get(&pid) {
            Some(prev) if prev.start_time == seen.start_time => {
                seen.cpu_ticks.saturating_sub(prev.cpu_ticks)
            }
            _ => 0,
        };
        self.next.insert(pid, seen);
        let comm = if stat.comm.bytes().any(|b| b.is_ascii_alphabetic()) {
            stat.comm.to_owned()
        } else {
            // Some programs set their name to a version number ("2.1.352"); a name without
            // letters says nothing, so use the executable's. Rare, so the extra read is cheap.
            self.executable_name(pid)
                .unwrap_or_else(|| stat.comm.to_owned())
        };

        let pages = if self.read_pid_file(pid, "statm") {
            parse_statm_private_pages(&self.buf).unwrap_or(0)
        } else {
            0
        };
        let memory = pages * self.page_size;

        // Processes with the same name are merged into one row.
        if let Some(&index) = self.group_index.get(&comm) {
            let group = &mut self.entries[index];
            group.count += 1;
            group.cpu_delta += cpu_delta;
            group.memory += memory;
            if cpu_delta > group.lead_cpu {
                group.pid = pid;
                group.lead_cpu = cpu_delta;
            }
            return;
        }
        self.group_index.insert(comm.clone(), self.entries.len());
        self.entries.push(Entry {
            pid,
            lead_cpu: cpu_delta,
            comm,
            count: 1,
            cpu_delta,
            memory,
        });
    }

    /// A readable name for a process whose `comm` has no letters, from its first `cmdline`
    /// argument (see [`name_from_argv0`]).
    fn executable_name(&self, pid: u32) -> Option<String> {
        let cmdline = fs::read(self.root.path(format!("proc/{pid}/cmdline"))).ok()?;
        let argv0 = cmdline
            .split(|&b| b == 0)
            .next()
            .filter(|a| !a.is_empty())?;
        name_from_argv0(&String::from_utf8_lossy(argv0))
    }

    /// Reads `<root>/proc/<pid>/<file>` into `buf`, reusing the path buffer.
    fn read_pid_file(&mut self, pid: u32, file: &str) -> bool {
        self.path.clear();
        let _ = write!(self.path, "{}/{pid}/{file}", self.proc_dir.display());
        read_path_into(Path::new(&self.path), &mut self.buf).is_ok()
    }

    fn usage(&self, entry: &Entry, total_delta: u64) -> ProcessUsage {
        let cmdline =
            fs::read(self.root.path(format!("proc/{}/cmdline", entry.pid))).unwrap_or_default();
        ProcessUsage {
            pid: entry.pid,
            name: display_name(&entry.comm, &cmdline, entry.count == 1),
            count: entry.count,
            cpu: if total_delta == 0 {
                0.0
            } else {
                (entry.cpu_delta as f64 / total_delta as f64).min(1.0) as f32
            },
            memory: entry.memory,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_with_spaces_and_parentheses() {
        // Fields: pid (comm) state ppid pgrp session tty tpgid flags minflt cminflt majflt
        // cmajflt utime stime cutime cstime priority nice threads itrealvalue starttime ...
        let line = "4287 (Web Content (x)) S 1 4287 4287 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 30 0 9876 1000000 2048 rest";
        let stat = parse_pid_stat(line).unwrap();
        assert_eq!(stat.comm, "Web Content (x)");
        assert_eq!(stat.flags, 4_194_560);
        assert_eq!(stat.cpu_ticks, 300);
        assert_eq!(stat.start_time, 9876);
    }

    #[test]
    fn accepts_negative_priority_and_nice() {
        // A real-time, niced process: priority -51, nice -20.
        let line = "77 (pipewire) S 1 77 77 0 -1 4194304 0 0 0 0 5 6 0 0 -51 -20 3 0 1234 0 0 rest";
        let stat = parse_pid_stat(line).unwrap();
        assert_eq!((stat.cpu_ticks, stat.start_time), (11, 1234));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(parse_pid_stat("garbage"), None);
        assert_eq!(parse_pid_stat("1 (x) S 1 2"), None);
        assert_eq!(parse_statm_private_pages("1"), None);
    }

    #[test]
    fn computes_private_pages_from_statm() {
        // size resident shared text lib data dt
        assert_eq!(
            parse_statm_private_pages("1000 300 120 10 0 200 0\n"),
            Some(180)
        );
        assert_eq!(
            parse_statm_private_pages("1000 100 120 10 0 200 0\n"),
            Some(0)
        );
    }

    #[test]
    fn improves_display_names() {
        assert_eq!(
            display_name("firefox", b"/usr/lib/firefox/firefox\0-new-tab\0", true),
            "firefox"
        );
        // comm truncated to 15 bytes, completed from the executable.
        assert_eq!(
            display_name("gnome-system-mo", b"/usr/bin/gnome-system-monitor\0", true),
            "gnome-system-monitor"
        );
        assert_eq!(
            display_name(
                "python3",
                b"/usr/bin/python3\0-u\0/opt/tool/sync.py\0",
                true
            ),
            "sync.py"
        );
        assert_eq!(
            display_name("python3.13", b"python3.13\0-m\0http.server\0", true),
            "http.server"
        );
        assert_eq!(
            display_name("gjs", b"gjs\0/usr/share/app/main.js\0", true),
            "main.js"
        );
        assert_eq!(
            display_name("python3", b"/usr/bin/python3\0sync.py\0", false),
            "python3"
        );
        assert_eq!(display_name("kworker", b"", true), "kworker");
    }

    struct FakeProc<'a> {
        pid: u32,
        comm: &'a str,
        flags: u64,
        ticks: u64,
        started: u64,
        /// resident - shared, in pages
        private: u64,
    }

    fn write_proc(base: &std::path::Path, p: &FakeProc<'_>) {
        let dir = base.join(format!("proc/{}", p.pid));
        fs::create_dir_all(&dir).unwrap();
        let line = format!(
            "{} ({}) S 1 1 1 0 -1 {} 0 0 0 0 {} 0 0 0 20 0 1 0 {} 0 0 rest\n",
            p.pid, p.comm, p.flags, p.ticks, p.started
        );
        fs::write(dir.join("stat"), line).unwrap();
        fs::write(
            dir.join("statm"),
            format!("9999 {} 10 1 0 1 0\n", p.private + 10),
        )
        .unwrap();
        fs::write(dir.join("cmdline"), format!("{}\0", p.comm)).unwrap();
    }

    fn proc(pid: u32, comm: &str, ticks: u64, private: u64) -> FakeProc<'_> {
        FakeProc {
            pid,
            comm,
            flags: 0,
            ticks,
            started: 5,
            private,
        }
    }

    fn temp_base(name: &str) -> std::path::PathBuf {
        let base =
            std::env::temp_dir().join(format!("g-stats-procs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        base
    }

    #[test]
    fn ranks_by_cpu_and_memory_and_skips_kernel_threads() {
        let base = temp_base("rank");
        write_proc(&base, &proc(10, "busy", 100, 10));
        write_proc(&base, &proc(11, "fat", 100, 1000));
        write_proc(
            &base,
            &FakeProc {
                flags: PF_KTHREAD,
                ..proc(12, "kthreadd", 100, 0)
            },
        );
        let mut scanner = ProcessScanner::new(Root::new(&base), 4096);

        let first = scanner.scan(10_000, 5);
        assert!(first.by_cpu.is_empty(), "no CPU baseline yet");
        let names: Vec<_> = first.by_memory.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["fat", "busy"]);
        assert_eq!(first.by_memory[0].memory, 1000 * 4096);

        write_proc(&base, &proc(10, "busy", 150, 10)); // +50 ticks
        write_proc(&base, &proc(11, "fat", 110, 1000)); // +10 ticks
        let second = scanner.scan(10_200, 5); // +200 ticks machine-wide
        let names: Vec<_> = second.by_cpu.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["busy", "fat"]);
        assert!((second.by_cpu[0].cpu - 0.25).abs() < 1e-6);
        assert!((second.by_cpu[1].cpu - 0.05).abs() < 1e-6);

        // A reused pid (new start time) does not inherit the old counters.
        write_proc(
            &base,
            &FakeProc {
                started: 99,
                ..proc(10, "other", 500, 10)
            },
        );
        let third = scanner.scan(10_400, 5);
        let other = third.by_cpu.iter().find(|p| p.pid == 10).unwrap();
        assert!(other.cpu.abs() < f32::EPSILON);

        // top = 1 limits both lists.
        let limited = scanner.scan(10_600, 1);
        assert_eq!((limited.by_cpu.len(), limited.by_memory.len()), (1, 1));
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn groups_processes_with_the_same_name() {
        let base = temp_base("group");
        write_proc(&base, &proc(20, "chrome", 100, 300));
        write_proc(&base, &proc(21, "chrome", 100, 200));
        write_proc(&base, &proc(22, "editor", 100, 400));
        let mut scanner = ProcessScanner::new(Root::new(&base), 4096);
        scanner.scan(1_000, 5);

        write_proc(&base, &proc(20, "chrome", 110, 300)); // +10
        write_proc(&base, &proc(21, "chrome", 140, 200)); // +40, the lead process
        write_proc(&base, &proc(22, "editor", 120, 400)); // +20
        let result = scanner.scan(1_100, 5);

        let chrome = &result.by_cpu[0];
        assert_eq!(
            (chrome.name.as_str(), chrome.count, chrome.pid),
            ("chrome", 2, 21)
        );
        assert!((chrome.cpu - 0.5).abs() < 1e-6);
        assert_eq!(result.by_memory[0].name, "chrome");
        assert_eq!(result.by_memory[0].memory, 500 * 4096);
        assert_eq!(result.by_memory[1].count, 1);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn replaces_names_without_letters_by_the_executable() {
        let base = temp_base("version-name");
        write_proc(&base, &proc(30, "claude", 100, 100));
        write_proc(&base, &proc(31, "2.1.352", 100, 300));
        fs::write(base.join("proc/31/cmdline"), b"/usr/bin/claude\0--daemon\0").unwrap();
        let mut scanner = ProcessScanner::new(Root::new(&base), 4096);
        let result = scanner.scan(1_000, 5);
        // Both now share the name "claude", so they are grouped.
        assert_eq!(result.by_memory.len(), 1);
        assert_eq!(
            (result.by_memory[0].name.as_str(), result.by_memory[0].count),
            ("claude", 2)
        );
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn derives_names_from_odd_argv0() {
        assert_eq!(
            name_from_argv0("claude bg-pty-host").as_deref(),
            Some("claude")
        );
        assert_eq!(
            name_from_argv0("/home/me/.local/share/claude/versions/2.1.352").as_deref(),
            Some("claude")
        );
        assert_eq!(
            name_from_argv0("/opt/tool/bin/1.0 --flag").as_deref(),
            Some("tool")
        );
        assert_eq!(
            name_from_argv0("nginx: worker process").as_deref(),
            Some("nginx")
        );
        assert_eq!(name_from_argv0("/usr/bin/42").as_deref(), None);
        assert_eq!(name_from_argv0("").as_deref(), None);
    }

    #[test]
    fn scans_the_live_system() {
        let mut scanner = ProcessScanner::new(Root::default(), 4096);
        let processes = scanner.scan(0, 5);
        // The test process itself is always there.
        assert_ne!(processes.by_memory.len(), 0);
    }
}

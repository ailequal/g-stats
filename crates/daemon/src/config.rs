//! Locating, loading and hot-reloading `config.toml`.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use g_stats_protocol::Config;

/// Default location: `$XDG_CONFIG_HOME/g-stats/config.toml`, falling back to
/// `~/.config/g-stats/config.toml`.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("g-stats").join("config.toml"))
}

/// Result of a (re)load.
#[derive(Debug)]
pub enum Loaded {
    /// A new effective configuration, with warnings about clamped values.
    Config(Config, Vec<String>),
    /// The file is broken; the previous configuration stays in effect.
    Error(String),
}

/// Identity of the file contents, cheap to obtain with one `stat()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    ino: u64,
    len: u64,
    mtime: i64,
    mtime_nsec: i64,
}

/// Watches the configuration file by polling its metadata once per tick.
///
/// Polling one `stat()` per tick costs about a microsecond and, unlike inotify, survives
/// editors that replace the file or the directory being created later. A change is only
/// applied once the file has been stable for one tick, so a save that happens in several
/// writes is not parsed half-way.
#[derive(Debug)]
pub struct ConfigWatcher {
    path: Option<PathBuf>,
    /// `None` means the file does not exist.
    applied: Option<Stamp>,
    pending: Pending,
}

/// A change seen on the previous tick and not applied yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Nothing,
    /// The file changed to this state (`None`: it was deleted).
    Seen(Option<Stamp>),
}

impl ConfigWatcher {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            applied: None,
            pending: Pending::Nothing,
        }
    }

    /// The configuration file path, if one could be determined.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Loads the file for the first time.
    pub fn load_initial(&mut self) -> Loaded {
        self.applied = self.path.as_deref().and_then(stamp);
        self.load()
    }

    /// Call once per tick. Returns a result only when the file changed and settled.
    pub fn poll(&mut self) -> Option<Loaded> {
        let current = self.path.as_deref().and_then(stamp);
        if current == self.applied {
            self.pending = Pending::Nothing;
            return None;
        }
        if self.pending == Pending::Seen(current) {
            self.pending = Pending::Nothing;
            self.applied = current;
            return Some(self.load());
        }
        self.pending = Pending::Seen(current);
        None
    }

    fn load(&self) -> Loaded {
        let Some(path) = &self.path else {
            return Loaded::Config(Config::default(), Vec::new());
        };
        match fs::read_to_string(path) {
            Ok(text) => match Config::from_toml(&text) {
                Ok((config, warnings)) => Loaded::Config(config, warnings),
                Err(err) => Loaded::Error(describe_toml_error(path, &text, &err)),
            },
            Err(err) if err.kind() == ErrorKind::NotFound => {
                Loaded::Config(Config::default(), Vec::new())
            }
            Err(err) => Loaded::Error(format!("{}: {err}", path.display())),
        }
    }
}

/// Turns a TOML error into one readable line: the file name, the line number and the
/// parser's message (for an unknown key, it names the key and lists the valid ones).
///
/// The error's own `Display` is a multi-line report with a source excerpt, made for a
/// monospace terminal; the dropdown's status line needs a short sentence instead.
fn describe_toml_error(path: &Path, text: &str, err: &toml::de::Error) -> String {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let message = err
        .message()
        .trim()
        .trim_end_matches('.')
        .replace('\n', " ");
    match err.span() {
        Some(span) => {
            let line = text[..span.start.min(text.len())].matches('\n').count() + 1;
            format!("{name}, line {line}: {message}")
        }
        None => format!("{name}: {message}"),
    }
}

/// Writes the documented default configuration to `path` unless a file is already there.
/// Missing parent directories are created. Never overwrites: the file is created with
/// `create_new`, so a file that appears concurrently is left alone.
pub fn ensure_file(path: &Path) -> std::io::Result<()> {
    use std::io::Write as _;
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file.write_all(g_stats_protocol::DEFAULT_CONFIG_TOML.as_bytes()),
        Err(err) if err.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(err) => Err(err),
    }
}

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some(Stamp {
        ino: meta.ino(),
        len: meta.len(),
        mtime: meta.mtime(),
        mtime_nsec: meta.mtime_nsec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("g-stats-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn missing_file_means_defaults() {
        let mut watcher = ConfigWatcher::new(Some(temp_dir("missing").join("config.toml")));
        assert!(matches!(watcher.load_initial(), Loaded::Config(c, _) if c == Config::default()));
        assert!(watcher.poll().is_none());
    }

    #[test]
    fn reload_waits_for_the_file_to_settle() {
        let path = temp_dir("reload").join("config.toml");
        let mut watcher = ConfigWatcher::new(Some(path.clone()));
        let _ = watcher.load_initial();

        fs::write(&path, "interval_ms = 2000\n").unwrap();
        assert!(
            watcher.poll().is_none(),
            "first sighting only marks the change as pending"
        );
        match watcher.poll() {
            Some(Loaded::Config(config, _)) => assert_eq!(config.interval_ms, 2000),
            other => panic!("expected a reload, got {other:?}"),
        }
        assert!(watcher.poll().is_none());
    }

    #[test]
    fn ensure_file_writes_defaults_once_and_never_overwrites() {
        let path = temp_dir("ensure").join("nested/dir/config.toml");
        ensure_file(&path).unwrap();
        let written = fs::read_to_string(&path).unwrap();
        assert_eq!(written, g_stats_protocol::DEFAULT_CONFIG_TOML);

        fs::write(&path, "interval_ms = 2000\n").unwrap();
        ensure_file(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "interval_ms = 2000\n");
    }

    #[test]
    fn broken_file_reports_a_one_line_error_with_the_line_number() {
        let path = temp_dir("broken").join("config.toml");
        fs::write(&path, "interval_ms = 1000\n[cpu]\nper_cor = false\n").unwrap();
        let mut watcher = ConfigWatcher::new(Some(path));
        match watcher.load_initial() {
            Loaded::Error(msg) => {
                assert!(!msg.contains('\n'), "{msg}");
                assert!(
                    msg.starts_with("config.toml, line 3: unknown field `per_cor`"),
                    "{msg}"
                );
            }
            other @ Loaded::Config(..) => panic!("expected an error, got {other:?}"),
        }
    }

    #[test]
    fn wrong_types_are_reported_too() {
        let path = temp_dir("types").join("config.toml");
        fs::write(&path, "interval_ms = \"fast\"\n").unwrap();
        let mut watcher = ConfigWatcher::new(Some(path));
        assert!(matches!(watcher.load_initial(), Loaded::Error(msg) if msg.contains("line 1")));
    }
}

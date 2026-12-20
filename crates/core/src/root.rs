use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Filesystem root under which `proc/` and `sys/` are looked up.
///
/// The live system uses `/`; tests use a fixture directory with the same layout.
#[derive(Debug, Clone)]
pub struct Root {
    base: PathBuf,
}

impl Default for Root {
    fn default() -> Self {
        Self::new("/")
    }
}

impl Root {
    pub fn new(base: impl Into<PathBuf>) -> Self {
        Self { base: base.into() }
    }

    /// Resolves a path relative to the root, e.g. `root.path("proc/stat")`.
    #[must_use]
    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.base.join(relative)
    }

    /// Reads a whole file into `buf`, replacing its contents and keeping its allocation.
    ///
    /// # Errors
    /// Any I/O error from opening or reading the file.
    pub fn read_into(&self, relative: impl AsRef<Path>, buf: &mut String) -> io::Result<()> {
        read_path_into(&self.path(relative), buf)
    }

    /// Reads a small file and returns it trimmed. Meant for one-off reads at start-up
    /// (topology, sensor labels), not for per-tick hot paths.
    ///
    /// # Errors
    /// Any I/O error from opening or reading the file.
    pub fn read_trimmed(&self, relative: impl AsRef<Path>) -> io::Result<String> {
        let mut buf = String::new();
        self.read_into(relative, &mut buf)?;
        let trimmed_len = buf.trim_end().len();
        buf.truncate(trimmed_len);
        Ok(buf)
    }
}

/// Reads a whole file into `buf`, replacing its contents and keeping its allocation.
///
/// `std::fs::read_to_string` first asks for the file size (`statx` + `lseek`), which is
/// useless for `/proc` and `/sys` files (they report a size of 0) and made a process scan
/// issue twice the system calls. Reading through `Take` uses the generic read loop instead:
/// plain `read(2)` calls into the buffer's spare capacity, without zero-filling it.
/// Invalid UTF-8 (possible in process names) is replaced, not treated as an error.
///
/// # Errors
/// Any I/O error from opening or reading the file.
pub fn read_path_into(path: &Path, buf: &mut String) -> io::Result<()> {
    let file = File::open(path)?;
    let mut bytes = std::mem::take(buf).into_bytes();
    bytes.clear();
    let result = file.take(u64::MAX).read_to_end(&mut bytes).map(|_| ());
    *buf = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => {
            // Rare: copy the repaired text back into the same allocation.
            let mut bytes = err.into_bytes();
            let repaired = String::from_utf8_lossy(&bytes).into_owned();
            bytes.clear();
            bytes.extend_from_slice(repaired.as_bytes());
            String::from_utf8(bytes).unwrap_or(repaired)
        }
    };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_files_larger_than_one_chunk_and_keeps_the_buffer() {
        let dir = std::env::temp_dir().join(format!("g-stats-root-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = "x".repeat(10_000);
        std::fs::write(dir.join("big"), &text).unwrap();
        std::fs::write(dir.join("bad"), b"name (\xff\xfe) S\n").unwrap();
        let root = Root::new(&dir);
        let mut buf = String::with_capacity(16_384);
        root.read_into("big", &mut buf).unwrap();
        assert_eq!(buf, text);
        let capacity = buf.capacity();
        root.read_into("bad", &mut buf).unwrap();
        assert!(buf.starts_with("name (") && buf.ends_with(") S\n"));
        root.read_into("big", &mut buf).unwrap();
        assert_eq!(buf.capacity(), capacity, "allocation is reused");
        assert!(root.read_into("missing", &mut buf).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reads_live_proc_files() {
        let mut buf = String::new();
        Root::default()
            .read_into("proc/self/stat", &mut buf)
            .unwrap();
        assert!(buf.contains('('));
    }
}

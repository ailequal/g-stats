//! The two halves of the line protocol: JSON lines out on stdout, commands in on stdin.

use std::io::{self, Write};
use std::os::fd::AsFd;
use std::time::Duration;

use g_stats_protocol::{ClientMessage, DaemonMessage};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

/// Longest accepted command line; anything longer is discarded as garbage.
const MAX_LINE: usize = 64 * 1024;

/// Writes one JSON object per line, reusing a single buffer.
#[derive(Debug)]
pub struct Output {
    buf: Vec<u8>,
    pretty: bool,
}

impl Output {
    pub fn new(pretty: bool) -> Self {
        Self {
            buf: Vec::with_capacity(1024),
            pretty,
        }
    }

    /// Serializes and writes a message, then flushes.
    ///
    /// # Errors
    /// Fails when stdout is closed (the reader went away), which ends the daemon.
    pub fn send(&mut self, msg: &DaemonMessage) -> io::Result<()> {
        self.buf.clear();
        if self.pretty {
            serde_json::to_writer_pretty(&mut self.buf, msg)?;
        } else {
            serde_json::to_writer(&mut self.buf, msg)?;
        }
        self.buf.push(b'\n');
        let mut stdout = io::stdout().lock();
        stdout.write_all(&self.buf)?;
        stdout.flush()
    }
}

/// What waiting on stdin produced.
#[derive(Debug)]
pub enum Input {
    /// The timeout expired; commands that arrived meanwhile were collected.
    Timeout,
    /// stdin reached end-of-file: the parent closed it, time to exit.
    Closed,
}

/// Reads newline-delimited commands from stdin without blocking the tick schedule.
#[derive(Debug)]
pub struct Commands {
    pending: Vec<u8>,
    chunk: Box<[u8; 4096]>,
    /// When false (e.g. `--once`), stdin is ignored and waiting is a plain sleep.
    enabled: bool,
}

impl Commands {
    pub fn new(enabled: bool) -> Self {
        Self {
            pending: Vec::new(),
            chunk: Box::new([0; 4096]),
            enabled,
        }
    }

    /// Waits up to `timeout` for input, appending decoded commands to `out`.
    ///
    /// Returns early as soon as at least one command arrived, so they are applied
    /// promptly; the caller simply waits again for the rest of the interval.
    ///
    /// # Errors
    /// Unexpected `poll`/`read` errors.
    pub fn wait(&mut self, timeout: Duration, out: &mut Vec<ClientMessage>) -> io::Result<Input> {
        if !self.enabled {
            std::thread::sleep(timeout);
            return Ok(Input::Timeout);
        }

        let stdin = io::stdin();
        let fd = stdin.as_fd();
        let timespec = Timespec {
            tv_sec: timeout.as_secs().try_into().unwrap_or(i64::MAX),
            tv_nsec: timeout.subsec_nanos().into(),
        };
        let mut fds = [PollFd::new(&fd, PollFlags::IN)];
        match poll(&mut fds, Some(&timespec)) {
            Ok(0) | Err(rustix::io::Errno::INTR) => return Ok(Input::Timeout),
            Ok(_) => {}
            Err(err) => return Err(err.into()),
        }

        let read = match rustix::io::read(fd, &mut self.chunk[..]) {
            Ok(n) => n,
            Err(rustix::io::Errno::INTR | rustix::io::Errno::AGAIN) => return Ok(Input::Timeout),
            Err(err) => return Err(err.into()),
        };
        if read == 0 {
            return Ok(Input::Closed);
        }
        self.pending.extend_from_slice(&self.chunk[..read]);
        self.drain_lines(out);
        Ok(Input::Timeout)
    }

    fn drain_lines(&mut self, out: &mut Vec<ClientMessage>) {
        let mut start = 0;
        while let Some(offset) = self.pending[start..].iter().position(|&b| b == b'\n') {
            let line = &self.pending[start..start + offset];
            start += offset + 1;
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            match serde_json::from_slice::<ClientMessage>(line) {
                Ok(msg) => out.push(msg),
                Err(err) => eprintln!(
                    "g-stats-daemon: ignoring invalid command {:?}: {err}",
                    String::from_utf8_lossy(line)
                ),
            }
        }
        self.pending.drain(..start);
        if self.pending.len() > MAX_LINE {
            eprintln!("g-stats-daemon: discarding an over-long command line");
            self.pending.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_commands_across_reads() {
        let mut commands = Commands::new(false);
        let mut out = Vec::new();
        commands
            .pending
            .extend_from_slice(b"{\"type\":\"set_detail\",\"enabled\":true}\n{\"type\":\"set_");
        commands.drain_lines(&mut out);
        assert_eq!(out, vec![ClientMessage::SetDetail { enabled: true }]);
        commands
            .pending
            .extend_from_slice(b"detail\",\"enabled\":false}\n\n");
        commands.drain_lines(&mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(commands.pending, b"");
    }

    #[test]
    fn skips_invalid_lines() {
        let mut commands = Commands::new(false);
        let mut out = Vec::new();
        commands
            .pending
            .extend_from_slice(b"nonsense\n{\"type\":\"set_detail\",\"enabled\":true}\n");
        commands.drain_lines(&mut out);
        assert_eq!(out.len(), 1);
    }
}

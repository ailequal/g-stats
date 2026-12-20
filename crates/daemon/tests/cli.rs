//! End-to-end tests of the `g-stats-daemon` binary: command-line options and the first
//! messages of the protocol, as the extension sees them.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn daemon() -> Command {
    Command::new(env!("CARGO_BIN_EXE_g-stats-daemon"))
}

fn temp_config(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("g-stats-cli-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.toml");
    std::fs::write(&path, text).unwrap();
    path
}

/// Runs `--once` and returns the `type` of every message, in order.
fn message_types(config: &PathBuf) -> (Vec<String>, Vec<serde_json::Value>) {
    let output = daemon()
        .arg("--once")
        .arg("--config")
        .arg(config)
        .output()
        .unwrap();
    assert!(output.status.success());
    let messages: Vec<serde_json::Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let types = messages
        .iter()
        .map(|m| m["type"].as_str().unwrap().to_owned())
        .collect();
    (types, messages)
}

#[test]
fn prints_version_help_and_default_config() {
    let version = daemon().arg("--version").output().unwrap();
    assert!(
        String::from_utf8(version.stdout)
            .unwrap()
            .starts_with("g-stats-daemon ")
    );

    let help = daemon().arg("--help").output().unwrap();
    assert!(
        String::from_utf8(help.stdout)
            .unwrap()
            .contains("--print-default-config")
    );

    let default = daemon().arg("--print-default-config").output().unwrap();
    assert_eq!(
        String::from_utf8(default.stdout).unwrap(),
        g_stats_protocol::DEFAULT_CONFIG_TOML
    );

    let bad = daemon().arg("--bogus").output().unwrap();
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn starts_with_hello_and_config_then_samples() {
    let config = temp_config("ok", "interval_ms = 250\n");
    let (types, messages) = message_types(&config);
    assert_eq!(types[..3], ["hello", "config", "interval"]);
    assert_eq!(messages[1]["config"]["interval_ms"], 250);
    assert_eq!(messages[2]["interval_ms"], 250);
    assert_eq!(messages[2]["power_saver"], false);
    assert!(types[3..].iter().all(|t| t == "sample"));
    assert!(
        messages.last().unwrap()["cpu"].is_object(),
        "--once waits for a complete sample"
    );
}

#[test]
fn once_finishes_without_any_widget() {
    // Nothing to read in the top bar: `--once` must still print a sample and exit.
    let config = temp_config("empty", "[panel]\nwidgets = []\n");
    let (types, messages) = message_types(&config);
    assert_eq!(types[..3], ["hello", "config", "interval"]);
    assert_eq!(types.last().unwrap(), "sample");
    assert_eq!(messages.last().unwrap()["seq"], 1);
}

#[test]
fn a_broken_file_runs_on_defaults_and_reports_the_error() {
    let config = temp_config("broken", "[cpu]\nper_cor = false\n");
    let (types, messages) = message_types(&config);
    // Defaults first (the extension clears its error line on every `config`), then the error.
    assert_eq!(types[..3], ["hello", "config", "error"]);
    assert_eq!(messages[1]["config"]["interval_ms"], 1000);
    let error = messages[2]["message"].as_str().unwrap();
    assert!(
        error.contains("line 2") && error.contains("per_cor"),
        "{error}"
    );
}

#[test]
fn exits_when_stdin_closes() {
    let mut child = daemon()
        .arg("--config")
        .arg(temp_config("stdin", ""))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(b"{\"type\":\"set_detail\",\"enabled\":true}\n")
        .unwrap();
    drop(stdin);
    let status = child.wait().unwrap();
    assert!(status.success());
}

/// Reads the daemon's messages on a thread, each with the time it arrived.
fn timed_messages(
    stdout: std::process::ChildStdout,
) -> mpsc::Receiver<(Instant, serde_json::Value)> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx
                .send((Instant::now(), serde_json::from_str(&line).unwrap()))
                .is_err()
            {
                break;
            }
        }
    });
    rx
}

/// Waits for the next message of a type, skipping others.
fn next_of(
    rx: &mpsc::Receiver<(Instant, serde_json::Value)>,
    kind: &str,
) -> (Instant, serde_json::Value) {
    loop {
        let (at, msg) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if msg["type"] == kind {
            return (at, msg);
        }
    }
}

/// Mean gap between the next `count` samples, in milliseconds.
fn mean_sample_gap_ms(rx: &mpsc::Receiver<(Instant, serde_json::Value)>, count: u32) -> u128 {
    let (first, _) = next_of(rx, "sample");
    let mut last = first;
    for _ in 0..count {
        last = next_of(rx, "sample").0;
    }
    last.duration_since(first).as_millis() / u128::from(count)
}

#[test]
fn power_saver_switches_the_interval_and_back() {
    let config = temp_config(
        "power",
        "interval_ms = 250\npower_saver_interval_ms = 600\n[panel]\nwidgets = [\"cpu\"]\n",
    );
    let mut child = daemon()
        .arg("--config")
        .arg(&config)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let rx = timed_messages(child.stdout.take().unwrap());

    let (_, msg) = next_of(&rx, "interval");
    assert_eq!(
        (msg["interval_ms"].as_u64(), msg["power_saver"].as_bool()),
        (Some(250), Some(false))
    );
    let normal = mean_sample_gap_ms(&rx, 4);
    assert!((230..=290).contains(&normal), "normal gap {normal} ms");

    stdin
        .write_all(b"{\"type\":\"set_power_saver\",\"enabled\":true}\n")
        .unwrap();
    let (_, msg) = next_of(&rx, "interval");
    assert_eq!(
        (msg["interval_ms"].as_u64(), msg["power_saver"].as_bool()),
        (Some(600), Some(true))
    );
    let saving = mean_sample_gap_ms(&rx, 3);
    assert!((570..=650).contains(&saving), "power saver gap {saving} ms");

    // Repeating the state changes nothing (no new `interval` message).
    stdin
        .write_all(b"{\"type\":\"set_power_saver\",\"enabled\":true}\n")
        .unwrap();
    stdin
        .write_all(b"{\"type\":\"set_power_saver\",\"enabled\":false}\n")
        .unwrap();
    let (left_at, msg) = next_of(&rx, "interval");
    assert_eq!(
        (msg["interval_ms"].as_u64(), msg["power_saver"].as_bool()),
        (Some(250), Some(false))
    );
    // Leaving power saver does not wait out the long interval: the next sample comes within
    // one normal interval.
    let (next_at, _) = next_of(&rx, "sample");
    assert!(
        next_at.duration_since(left_at) <= Duration::from_millis(300),
        "first sample after leaving power saver came {:?} later",
        next_at.duration_since(left_at)
    );
    let back = mean_sample_gap_ms(&rx, 4);
    assert!(
        (230..=290).contains(&back),
        "gap after leaving power saver {back} ms"
    );

    drop(stdin);
    assert!(child.wait().unwrap().success());
}

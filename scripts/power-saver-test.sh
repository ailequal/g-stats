#!/usr/bin/env bash
# Headless check of the automatic power saver interval, in an isolated, invisible GNOME
# Shell. Your real power mode is never read or changed: a fake power-profiles-daemon
# (scripts/fake-power-profiles.py) runs on the test session's private bus, and the
# extension is pointed at it with the test hook G_STATS_TEST_POWER_PROFILES_BUS=session.
# Switching the mode goes through D-Bus Properties.Set, as GNOME's Power Mode menu does.
#
# For each step it checks the logs and counts the daemon's real ticks over 10 s: the daemon
# makes exactly one write(2) per message (one JSON line per tick, `syscw` in
# /proc/<pid>/io), so the count is 10 at 1 s and 5 at 2 s, give or take one.
#
# Steps: balanced (1 s) → power saver (2 s) → daemon killed and restarted while in power
# saver (must come back at 2 s) → balanced (1 s) → power saver, then the service stops
# (must fall back to 1 s).
#
# Usage: scripts/power-saver-test.sh   (expects `just build` to have run)
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dev="$repo/.dev/power-saver-test"

# The Python helpers run with uv (scripts/python.sh). Prepare their environment now, while
# uv's download cache is still the usual one.
"$repo/scripts/python.sh" --sync

rm -rf "$dev"
mkdir -p "$dev/data/gnome-shell/extensions" "$dev/config" "$dev/cache"
cp -r "$repo/build/extension" "$dev/data/gnome-shell/extensions/$uuid"
export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
# g-stats logs routine events (enabled, daemon started, first readings) as debug messages.
export G_MESSAGES_DEBUG="GNOME Shell"
export PS_UUID="$uuid" PS_LOG="$dev/shell.log" PS_REPO="$repo"
export G_STATS_TEST_POWER_PROFILES_BUS=session

dbus-run-session -- bash -c '
    set -euo pipefail
    "$PS_REPO/scripts/sandbox-settings.sh" "$PS_UUID"
    "$PS_REPO/scripts/python.sh" "$PS_REPO/scripts/fake-power-profiles.py" balanced >>"$PS_LOG" 2>&1 &
    fake=$!
    gdbus wait --session --timeout 5 org.freedesktop.UPower.PowerProfiles
    gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
        --wayland-display=g-stats-power --virtual-monitor 1920x1080 >>"$PS_LOG" 2>&1 &
    shell=$!
    status=0
    fail() { echo "FAIL: $*"; status=1; }
    daemon_pid() { pgrep -P "$shell" -f g-stats-daemon | head -1; }
    set_profile() {
        gdbus call --session --dest org.freedesktop.UPower.PowerProfiles \
            --object-path /org/freedesktop/UPower/PowerProfiles \
            --method org.freedesktop.DBus.Properties.Set \
            org.freedesktop.UPower.PowerProfiles ActiveProfile "<\"$1\">" >/dev/null
    }
    # Messages written by the daemon over 10 s: one per tick.
    ticks() {
        local pid a b
        pid="$(daemon_pid)"
        a="$(awk "/^syscw/ {print \$2}" "/proc/$pid/io")"
        sleep 10
        b="$(awk "/^syscw/ {print \$2}" "/proc/$pid/io")"
        echo $((b - a))
    }
    expect_rate() {
        local label="$1" expected_ms="$2" n expected
        n="$(ticks)"
        expected=$((10000 / expected_ms))
        if (( n >= expected - 1 && n <= expected + 1 )); then
            echo "$label: $n ticks in 10 s (expected $expected: every $expected_ms ms)"
        else
            fail "$label: $n ticks in 10 s, expected $expected (every $expected_ms ms)"
        fi
    }
    expect_log() {
        grep -q -- "$1" "$PS_LOG" && echo "   log: $1" || fail "missing log line: $1"
    }

    sleep 6
    gnome-extensions info "$PS_UUID" | grep -q "State: ACTIVE" || fail "extension not ACTIVE"
    expect_rate "1. Balanced" 1000

    set_profile power-saver; sleep 2
    expect_log "power mode: power saver"
    expect_log "refreshing every 2000 ms (power saver)"
    expect_rate "2. Power saver" 2000

    before="$(daemon_pid)"
    kill "$before"; sleep 3
    after="$(daemon_pid)"
    [[ -n "$after" && "$after" != "$before" ]] || fail "daemon was not restarted"
    [[ "$(grep -c "refreshing every 2000 ms (power saver)" "$PS_LOG")" -ge 2 ]] \
        && echo "   restarted daemon was told about power saver again" \
        || fail "restarted daemon not switched to power saver"
    expect_rate "3. Power saver, restarted daemon" 2000

    set_profile balanced; sleep 2
    expect_log "power mode: not power saver"
    expect_log "refreshing every 1000 ms"
    expect_rate "4. Balanced again" 1000

    set_profile power-saver; sleep 2
    kill "$fake"; wait "$fake" 2>/dev/null || true; sleep 2
    [[ "$(grep -c "power mode: not power saver" "$PS_LOG")" -ge 2 ]] \
        && echo "   service gone: back to not power saver" || fail "service loss not handled"
    expect_rate "5. Service stopped" 1000

    gnome-extensions disable "$PS_UUID"; sleep 1
    [[ -z "$(daemon_pid)" ]] && echo "Daemon: stopped after disable" || fail "daemon still running"
    kill "$shell"; wait "$shell" 2>/dev/null || true
    exit "$status"
' 2>>"$dev/session.log" && result=0 || result=$?

echo "--- related log lines ($PS_LOG) ---"
grep -E "\[g-stats\]|g-stats-daemon:|fake power-profiles|JS ERROR|TypeError" "$PS_LOG" | head -30 || true
[[ $result -eq 0 ]] && echo "POWER SAVER TEST PASSED" || echo "POWER SAVER TEST FAILED"
exit "$result"

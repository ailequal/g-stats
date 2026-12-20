#!/usr/bin/env bash
# Headless check of the battery widget and dropdown section, in an isolated, invisible GNOME
# Shell. Your real UPower is never used: a fake one (scripts/fake-upower.py) runs on the test
# session's private bus, and the extension is pointed at it with the test hook
# G_STATS_TEST_UPOWER_BUS=session.
#
# Steps: discharging → charging → plugged in, not charging → discharging again → a second
# battery added, then removed → UPower stops → UPower comes back → no battery at all
# (a desktop). Each state change must appear in the log with the widget's text; screenshots
# of the top bar and the dropdown are saved per step for a visual check.
#
# Usage: scripts/battery-test.sh [screenshot-dir]   (expects `just build` to have run)
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dev="$repo/.dev/battery-test"
shots="$(realpath -m "${1:-$dev/shots}")"

# The Python helpers run with uv (scripts/python.sh). Prepare their environment now, while
# uv's download cache is still the usual one.
"$repo/scripts/python.sh" --sync

rm -rf "$dev"
mkdir -p "$dev/data/gnome-shell/extensions" "$dev/config/g-stats" "$dev/cache" "$shots"
cp -r "$repo/build/extension" "$dev/data/gnome-shell/extensions/$uuid"
printf '[panel]\nwidgets = ["network", "memory", "cpu", "sensors", "battery"]\n' \
    >"$dev/config/g-stats/config.toml"
export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
# g-stats logs routine events (enabled, daemon started, first readings) as debug messages.
export G_MESSAGES_DEBUG="GNOME Shell"
export BT_UUID="$uuid" BT_LOG="$dev/shell.log" BT_REPO="$repo" BT_SHOTS="$shots"
export G_STATS_TEST_UPOWER_BUS=session G_STATS_TEST_OPEN_DROPDOWN=1

dbus-run-session -- bash -c '
    set -euo pipefail
    "$BT_REPO/scripts/sandbox-settings.sh" "$BT_UUID"
    start_fake() {
        "$BT_REPO/scripts/python.sh" "$BT_REPO/scripts/fake-upower.py" "$@" >>"$BT_LOG" 2>&1 &
        fake=$!
        gdbus wait --session --timeout 5 org.freedesktop.UPower
    }
    start_fake
    gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
        --wayland-display=g-stats-battery --virtual-monitor 1920x1080 >>"$BT_LOG" 2>&1 &
    shell=$!
    status=0
    fail() { echo "FAIL: $*"; status=1; }
    ctl() {
        gdbus call --session --dest org.freedesktop.UPower --object-path /org/gstats/FakeUPower \
            --method "org.gstats.FakeUPower.$1" "${@:2}" >/dev/null
        sleep 1.5
    }
    display=/org/freedesktop/UPower/devices/DisplayDevice
    # Expects the log line for a state change, the Nth time it appears.
    expect() {
        local line="$1" times="${2:-1}"
        if [[ "$(grep -cF -- "[g-stats] battery: $line" "$BT_LOG")" -ge "$times" ]]; then
            echo "   log: battery: $line"
        else
            fail "missing log line: battery: $line"
        fi
    }
    shot() {
        "$BT_REPO/scripts/python.sh" "$BT_REPO/scripts/shell-screenshot.py" "$BT_SHOTS/$1.png" 0 0 1920 1080 || fail "screenshot $1"
    }

    sleep 7
    gnome-extensions info "$BT_UUID" | grep -q "State: ACTIVE" || fail "extension not ACTIVE"
    echo "1. Discharging"; expect "discharging (10.7 W)"; shot 1-discharging

    echo "2. Charging"
    ctl Update "$display" "{\"State\": <uint32 1>, \"EnergyRate\": <25.0>, \"TimeToEmpty\": <int64 0>, \"TimeToFull\": <int64 3900>}"
    expect "charging (+25.0 W)"; shot 2-charging

    echo "3. Plugged in, not charging (charge threshold)"
    ctl Update "$display" "{\"State\": <uint32 5>, \"EnergyRate\": <0.0>, \"TimeToFull\": <int64 0>}"
    expect "plugged (AC)"; shot 3-plugged

    echo "4. Discharging again, at 14.9 W"
    ctl Update "$display" "{\"State\": <uint32 2>, \"EnergyRate\": <14.9>, \"TimeToEmpty\": <int64 6500>}"
    expect "discharging (14.9 W)"; shot 4-discharging

    echo "5. A second battery appears (health and cycles combine)"
    ctl AddDevice /org/freedesktop/UPower/devices/battery_BAT1 \
        "{\"NativePath\": <\"BAT1\">, \"Type\": <uint32 2>, \"PowerSupply\": <true>, \"EnergyFull\": <22.0>, \"EnergyFullDesign\": <23.5>, \"ChargeCycles\": <120>}"
    shot 5-two-batteries

    echo "6. The second battery is removed"
    ctl RemoveDevice /org/freedesktop/UPower/devices/battery_BAT1
    shot 6-one-battery

    echo "7. UPower stops"
    kill "$fake"; wait "$fake" 2>/dev/null || true; sleep 2
    expect "none"; shot 7-no-upower

    echo "8. UPower comes back"
    start_fake; sleep 2
    expect "discharging (10.7 W)" 2; shot 8-upower-back

    echo "9. No battery at all (a desktop)"
    ctl Update "$display" "{\"Type\": <uint32 0>, \"IsPresent\": <false>, \"State\": <uint32 0>}"
    expect "none" 2; shot 9-desktop

    gnome-extensions disable "$BT_UUID"; sleep 1
    kill "$fake" "$shell"; wait "$shell" 2>/dev/null || true
    exit "$status"
' 2>>"$dev/session.log" && result=0 || result=$?

echo "--- related log lines ($BT_LOG) ---"
grep -E "\[g-stats\] battery|fake upower|JS ERROR|TypeError|SyntaxError" "$BT_LOG" | head -30 || true
echo "Screenshots: $shots"
[[ $result -eq 0 ]] && echo "BATTERY TEST PASSED" || echo "BATTERY TEST FAILED"
exit "$result"

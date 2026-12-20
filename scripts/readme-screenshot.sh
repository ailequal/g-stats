#!/usr/bin/env bash
# Takes the README screenshot, docs/screenshot.png: g-stats with the default configuration
# (no config file), its top bar and its open dropdown, in an isolated, invisible GNOME Shell
# (Ubuntu's light style, 1920×1080 at 100 %). Your real session is never touched.
#
# The values are live, from this machine, except what is private: the daemon runs behind
# scripts/screenshot-daemon.py, which replaces the IP address, the process names and the
# interface name, and the battery comes from the fake UPower of the battery test
# (discharging at 10.7 W). The shell runs for a minute first, so the history charts are full.
#
# Usage: scripts/readme-screenshot.sh [output.png] [seconds]   (expects `just build`)
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dev="$repo/.dev/readme-screenshot"
out="$(realpath -m "${1:-$repo/docs/screenshot.png}")"
seconds="${2:-65}"

"$repo/scripts/python.sh" --sync

rm -rf "$dev"
mkdir -p "$dev/data/gnome-shell/extensions" "$dev/config" "$dev/cache" "$(dirname "$out")"
ext="$dev/data/gnome-shell/extensions/$uuid"
cp -r "$repo/build/extension" "$ext"
# The extension starts bin/g-stats-daemon: here, the real daemon behind the privacy filter.
mv "$ext/bin/g-stats-daemon" "$ext/bin/g-stats-daemon.real"
cat >"$ext/bin/g-stats-daemon" <<EOF
#!/usr/bin/env bash
exec "$repo/scripts/python.sh" "$repo/scripts/screenshot-daemon.py" "$ext/bin/g-stats-daemon.real" "\$@"
EOF
chmod +x "$ext/bin/g-stats-daemon"

export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
export G_STATS_TEST_UPOWER_BUS=session G_STATS_TEST_OPEN_DROPDOWN=1
export RS_UUID="$uuid" RS_REPO="$repo" RS_LOG="$dev/shell.log" RS_OUT="$out" RS_SECONDS="$seconds"

dbus-run-session -- bash -c '
    set -euo pipefail
    "$RS_REPO/scripts/sandbox-settings.sh" "$RS_UUID"
    "$RS_REPO/scripts/python.sh" "$RS_REPO/scripts/fake-upower.py" >>"$RS_LOG" 2>&1 &
    fake=$!
    gdbus wait --session --timeout 5 org.freedesktop.UPower
    gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
        --wayland-display=g-stats-readme --virtual-monitor 1920x1080 >>"$RS_LOG" 2>&1 &
    shell=$!
    echo "Waiting $RS_SECONDS s for the history charts to fill..."
    sleep "$RS_SECONDS"
    status=0
    gnome-extensions info "$RS_UUID" | grep -q "State: ACTIVE" || { echo "g-stats is not ACTIVE"; status=1; }
    # The right end of the top bar and the dropdown below it.
    "$RS_REPO/scripts/python.sh" "$RS_REPO/scripts/shell-screenshot.py" "$RS_OUT" 1440 0 480 1046 \
        || status=1
    kill "$shell" "$fake"; wait "$shell" 2>/dev/null || true
    exit "$status"
' 2>>"$dev/session.log"
echo "Saved $out"

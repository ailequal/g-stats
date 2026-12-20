#!/usr/bin/env bash
# Headless check of `just install` / `just reload` in an isolated, invisible GNOME Shell,
# including the switch from the standard layout (a zip install). The phases mirror a real session:
#
# 1. The standard layout is installed (as a release zip would be) and the
#    shell starts.
# 2. The reloadable layout is installed over it and the extension is disabled and enabled,
#    as `just reload` does, without a re-login. The shell still runs the old code; it must
#    keep working (a daemon must run, through the compatibility links).
# 3. The shell restarts (a log-out and log-in): the loader must run the newest build.
# 4. Another build is installed and reloaded: its own modules must run (its extension.js logs
#    its URL), with exactly one daemon, from its folder.
# 5. A third install deletes the oldest build; disabling stops the daemon.
#
# Usage: scripts/reload-test.sh   (expects `just build` to have run)
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dev="$repo/.dev/reload-test"

rm -rf "$dev"
mkdir -p "$dev/data/gnome-shell/extensions" "$dev/config" "$dev/cache"
export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
# g-stats logs routine events (enabled, daemon started, first readings) as debug messages.
export G_MESSAGES_DEBUG="GNOME Shell"
export RT_UUID="$uuid" RT_LOG="$dev/shell.log" RT_REPO="$repo"
export RT_TARGET="$dev/data/gnome-shell/extensions/$uuid"

# Phase 1 layout: the staged extension as is.
cp -r "$repo/build/extension" "$RT_TARGET"

dbus-run-session -- bash -c '
    set -euo pipefail
    "$RT_REPO/scripts/sandbox-settings.sh" "$RT_UUID"
    status=0
    fail() { echo "FAIL: $*"; status=1; }
    start_shell() {
        gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
            --wayland-display=g-stats-reload --virtual-monitor 1920x1080 >>"$RT_LOG" 2>&1 &
        shell=$!
        sleep 6
    }
    stop_shell() { kill "$shell"; wait "$shell" 2>/dev/null || true; }
    daemons() { pgrep -a -P "$shell" -f g-stats-daemon || true; }
    one_daemon_from() {
        local running
        running="$(daemons)"
        [[ "$(echo "$running" | grep -c .)" == 1 && "$running" == *"$1"* ]]
    }
    install_build() {
        "$RT_REPO/scripts/install-extension.sh" "$RT_REPO/build/extension" \
            "$RT_REPO/build/dev-loader.js" "$RT_TARGET" >/dev/null
        cat "$RT_TARGET/builds/current"
    }
    reload() {
        gnome-extensions disable "$RT_UUID"; gnome-extensions enable "$RT_UUID"; sleep 3
    }
    ran() { grep -q "enabled: file://$RT_TARGET/$1extension.js" "$RT_LOG"; }

    start_shell
    ran "" && one_daemon_from "$RT_TARGET/bin/" \
        && echo "1. Standard layout: running" || fail "standard layout did not start"

    first="$(install_build)"
    reload
    one_daemon_from "$RT_TARGET/bin/g-stats-daemon" \
        && echo "2. Reload before re-login: old code still works (daemon through bin link)" \
        || fail "old code broke after reload: daemons: $(daemons)"

    stop_shell
    start_shell
    ran "builds/$first/" && one_daemon_from "/builds/$first/bin/" \
        && echo "3. After re-login: loader runs build $first" || fail "loader did not start build $first"

    second="$(install_build)"
    reload
    ran "builds/$second/" && echo "4. Reload: build $second running, no re-login" \
        || fail "build $second did not start"
    one_daemon_from "/builds/$second/bin/" && echo "   Daemon: one, from build $second" \
        || fail "daemons: $(daemons)"
    gnome-extensions info "$RT_UUID" | grep -q "State: ACTIVE" || fail "extension not ACTIVE"

    third="$(install_build)"
    left="$(ls "$RT_TARGET/builds" | grep -v current | sort | tr "\n" " ")"
    [[ "$left" == "$(printf "%s\n" "$second" "$third" | sort | tr "\n" " ")" ]] \
        && echo "5. Cleanup: only the last two builds kept" || fail "builds left: $left"
    gnome-extensions disable "$RT_UUID"; sleep 1
    [[ -z "$(daemons)" ]] && echo "   Daemon: stopped after disable" || fail "daemon still running"

    stop_shell
    exit "$status"
' 2>>"$dev/session.log" && result=0 || result=$?

echo "--- g-stats related log lines ($RT_LOG) ---"
grep -iE "\[g-stats\]|JS ERROR|TypeError|SyntaxError|ReferenceError" "$RT_LOG" | head -20 || true
[[ $result -eq 0 ]] && echo "RELOAD TEST PASSED" || echo "RELOAD TEST FAILED"
exit "$result"

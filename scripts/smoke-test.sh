#!/usr/bin/env bash
# Headless smoke test: starts an isolated, invisible GNOME Shell with the staged extension,
# checks that the extension reaches the ACTIVE state and that its daemon is running, then
# shuts everything down. Your real session and settings are not touched.
#
# Usage: scripts/smoke-test.sh [seconds-to-run] [screenshot.png]
#   (expects `just build` to have run; the screenshot covers the top bar)
#
# With a screenshot path, the dropdown is opened by the extension's test hook
# (G_STATS_TEST_OPEN_DROPDOWN) and saved as <screenshot>-dropdown.png. A second phase then
# checks configuration hot reload: it writes a config that moves g-stats to the left box and
# reorders the widgets, waits, and saves <screenshot>-reload.png.
#
# Set G_STATS_SMOKE_CONFIG=<file> to start the sandbox with that config.toml (for example to
# check how an option looks, or how a broken file is reported in the dropdown).
# Set G_STATS_SMOKE_DROPDOWN=0 to leave the dropdown closed (no -dropdown.png): the top bar
# shot then shows the button unpressed, as it normally looks.
# Set G_STATS_SMOKE_MONITOR=<W>x<H> for another screen size (default 1920x1080), for example
# 1366x768 to check that a tall dropdown scrolls on a small screen, and
# G_STATS_SMOKE_SCALE=<scale> for display scaling (1.25, 1.5, 2...; fractional scales as in
# Settings → Displays). Screenshots are then taken at the scaled size.
# Set G_STATS_SMOKE_SCHEME=prefer-dark (or default, prefer-light) for the dark or light style,
# as in Settings → Appearance.
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dev="$repo/.dev/smoke"
seconds="${1:-6}"
screenshot="${2:-}"
if [[ -n "$screenshot" ]]; then
    screenshot="$(realpath -m "$screenshot")"
    # GNOME Shell's screenshot service does not create folders.
    mkdir -p "$(dirname "$screenshot")"
fi

# Screenshots and display scaling use Python helpers, run with uv (scripts/python.sh).
# Prepare their environment now, while uv's download cache is still the usual one; a plain
# smoke test needs neither.
if [[ -n "$screenshot" || -n "${G_STATS_SMOKE_SCALE:-}" ]]; then
    "$repo/scripts/python.sh" --sync
fi

rm -rf "$dev"
mkdir -p "$dev/data/gnome-shell/extensions" "$dev/config" "$dev/cache"
cp -r "$repo/build/extension" "$dev/data/gnome-shell/extensions/$uuid"
if [[ -n "${G_STATS_SMOKE_CONFIG:-}" ]]; then
    mkdir -p "$dev/config/g-stats"
    cp "$G_STATS_SMOKE_CONFIG" "$dev/config/g-stats/config.toml"
fi

export XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache"
# g-stats logs routine events (enabled, daemon started, first readings) as debug messages.
export G_MESSAGES_DEBUG="GNOME Shell"
export SMOKE_UUID="$uuid" SMOKE_SECONDS="$seconds" SMOKE_LOG="$dev/shell.log"
export SMOKE_SCREENSHOT="$screenshot" SMOKE_SCRIPTS="$repo/scripts"
export SMOKE_DROPDOWN="${G_STATS_SMOKE_DROPDOWN:-1}"
export SMOKE_MONITOR="${G_STATS_SMOKE_MONITOR:-1920x1080}"
export SMOKE_SCALE="${G_STATS_SMOKE_SCALE:-}"
export SMOKE_SCHEME="${G_STATS_SMOKE_SCHEME:-}"
[[ -n "$screenshot" && "$SMOKE_DROPDOWN" != 0 ]] && export G_STATS_TEST_OPEN_DROPDOWN=1

dbus-run-session -- bash -c '
    set -euo pipefail
    "$SMOKE_SCRIPTS/sandbox-settings.sh" "$SMOKE_UUID"
    if [[ -n "$SMOKE_SCHEME" ]]; then
        gsettings set org.gnome.desktop.interface color-scheme "$SMOKE_SCHEME"
    fi
    gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
        --wayland-display=g-stats-smoke --virtual-monitor "$SMOKE_MONITOR" >"$SMOKE_LOG" 2>&1 &
    shell=$!
    # The logical screen size (in shell coordinates) that screenshots cover.
    screen="$SMOKE_MONITOR"
    if [[ -n "$SMOKE_SCALE" ]]; then
        # Applied as soon as the shell answers on D-Bus, before the dropdown opens (3 s).
        for _ in $(seq 20); do
            gdbus introspect --session --dest org.gnome.Mutter.DisplayConfig \
                --object-path /org/gnome/Mutter/DisplayConfig >/dev/null 2>&1 && break
            sleep 0.1
        done
        screen="$("$SMOKE_SCRIPTS/python.sh" "$SMOKE_SCRIPTS/shell-display-scale.py" "$SMOKE_SCALE")" || exit 1
        echo "Display scale: $SMOKE_SCALE (logical screen $screen)"
    fi
    width="${screen%x*}"; height="${screen#*x}"
    sleep "$SMOKE_SECONDS"
    status=0
    info="$(gnome-extensions info "$SMOKE_UUID" 2>&1 || true)"
    echo "$info" | grep -E "State|Version" || true
    echo "Other extensions enabled in the sandbox: $(gnome-extensions list --enabled | grep -vc "$SMOKE_UUID" || true)"
    echo "$info" | grep -q "State: ACTIVE" || status=1
    if [[ -n "$SMOKE_SCREENSHOT" ]]; then
        if [[ "$SMOKE_DROPDOWN" != 0 ]]; then
            "$SMOKE_SCRIPTS/python.sh" "$SMOKE_SCRIPTS/shell-screenshot.py" "${SMOKE_SCREENSHOT%.png}-dropdown.png" 0 0 "$width" "$height" || status=1
        fi
        "$SMOKE_SCRIPTS/python.sh" "$SMOKE_SCRIPTS/shell-screenshot.py" "$SMOKE_SCREENSHOT" 0 0 "$width" 40 || status=1
        mkdir -p "$XDG_CONFIG_HOME/g-stats"
        printf "[panel]\nbox = \"left\"\nwidgets = [\"sensors\", \"cpu\", \"memory\"]\n" \
            > "$XDG_CONFIG_HOME/g-stats/config.toml"
        sleep 4
        "$SMOKE_SCRIPTS/python.sh" "$SMOKE_SCRIPTS/shell-screenshot.py" "${SMOKE_SCREENSHOT%.png}-reload.png" 0 0 "$width" 40 || status=1
    fi
    if pgrep -P "$shell" -f g-stats-daemon >/dev/null; then
        echo "Daemon: running (pid $(pgrep -P "$shell" -f g-stats-daemon))"
    else
        echo "Daemon: NOT running"; status=1
    fi
    gnome-extensions disable "$SMOKE_UUID"; sleep 1
    if pgrep -P "$shell" -f g-stats-daemon >/dev/null; then
        echo "Daemon: still running after disable"; status=1
    else
        echo "Daemon: stopped after disable"
    fi
    kill "$shell"; wait "$shell" 2>/dev/null || true
    exit "$status"
' 2>>"$dev/session.log" && result=0 || result=$?

echo "--- g-stats related log lines ($SMOKE_LOG) ---"
grep -iE "g-stats|JS ERROR|JS WARNING|TypeError|SyntaxError|ReferenceError" "$SMOKE_LOG" | head -40 || true
[[ $result -eq 0 ]] && echo "SMOKE TEST PASSED" || echo "SMOKE TEST FAILED"
exit "$result"

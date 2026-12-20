#!/usr/bin/env bash
# Measures how much CPU time g-stats adds to gnome-shell itself.
#
# Runs an isolated headless GNOME Shell (same sandbox as smoke-test.sh) several times, with
# and without the extension enabled, alternating to spread out background noise. After a
# warm-up it reads gnome-shell's on-CPU nanoseconds from /proc/<pid>/schedstat over a fixed
# window. Prints the per-run values and the difference of the medians.
#
# A freshly started shell keeps doing start-up work for a while (app indexing, settling
# services), which shows up as noise; the warm-up and the medians reduce it, but treat
# small differences with care.
#
# Usage: scripts/measure-shell-cost.sh [runs-per-variant] [window-seconds]
#   (expects `just build` to have run)
#
# Set G_STATS_MEASURE_CONFIG=<file> to run the "with g-stats" variant with that config.toml,
# for example an empty widget list to separate the cost of the data flow from the cost of
# redrawing the top bar.
set -euo pipefail

uuid="g-stats@ailequal.github.io"
repo="$(cd "$(dirname "$0")/.." && pwd)"
runs="${1:-3}"
window="${2:-30}"
warmup=20

measure() {
    local enabled="$1" dev
    # A fresh directory per run: session services can still be writing to the previous one.
    mkdir -p "$repo/.dev/measure"
    dev="$(mktemp -d "$repo/.dev/measure/run.XXXXXX")"
    mkdir -p "$dev/data/gnome-shell/extensions" "$dev/config" "$dev/cache"
    cp -r "$repo/build/extension" "$dev/data/gnome-shell/extensions/$uuid"
    if [[ -n "${G_STATS_MEASURE_CONFIG:-}" ]]; then
        mkdir -p "$dev/config/g-stats"
        cp "$G_STATS_MEASURE_CONFIG" "$dev/config/g-stats/config.toml"
    fi
    XDG_CONFIG_HOME="$dev/config" XDG_DATA_HOME="$dev/data" XDG_CACHE_HOME="$dev/cache" \
    M_ENABLED="$enabled" M_UUID="$uuid" M_WARMUP="$warmup" M_WINDOW="$window" \
    M_OUT="$dev/result" M_SCRIPTS="$repo/scripts" dbus-run-session -- bash -c '
        set -euo pipefail
        if [[ "$M_ENABLED" == 1 ]]; then
            "$M_SCRIPTS/sandbox-settings.sh" "$M_UUID"
        else
            "$M_SCRIPTS/sandbox-settings.sh"
        fi
        gnome-shell --headless --wayland --no-x11 --mode=ubuntu \
            --wayland-display=g-stats-measure --virtual-monitor 1920x1080 >/dev/null 2>&1 &
        shell=$!
        sleep "$M_WARMUP"
        a=$(cut -d" " -f1 /proc/$shell/schedstat)
        d=$(pgrep -P "$shell" -f g-stats-daemon || true)
        da=0; [[ -n "$d" ]] && da=$(cut -d" " -f1 /proc/$d/schedstat)
        sleep "$M_WINDOW"
        b=$(cut -d" " -f1 /proc/$shell/schedstat)
        db=0; [[ -n "$d" ]] && db=$(cut -d" " -f1 /proc/$d/schedstat)
        # A file, not stdout: session services print to stdout while shutting down.
        echo "$(( (b - a) / 1000000 )) $(( (db - da) / 1000000 ))" > "$M_OUT"
        kill "$shell"; wait "$shell" 2>/dev/null || true
    ' >/dev/null 2>&1
    cat "$dev/result"
}

declare -a with without
for ((i = 1; i <= runs; i++)); do
    read -r shell_ms _ < <(measure 0); without+=("$shell_ms")
    echo "run $i without g-stats: gnome-shell ${shell_ms} ms on-CPU in ${window} s"
    read -r shell_ms daemon_ms < <(measure 1); with+=("$shell_ms")
    echo "run $i with g-stats:    gnome-shell ${shell_ms} ms on-CPU in ${window} s (daemon ${daemon_ms} ms)"
done

"$repo/scripts/python.sh" - "$window" "${without[*]}" "${with[*]}" <<'PY'
import sys
window = float(sys.argv[1])
without = [int(v) for v in sys.argv[2].split()]
with_ = [int(v) for v in sys.argv[3].split()]
import statistics
med = statistics.median
diff = med(with_) - med(without)
print(f"median without: {med(without):.0f} ms, with: {med(with_):.0f} ms "
      f"(ranges {min(without)}-{max(without)} / {min(with_)}-{max(with_)})")
print(f"difference of medians: {diff:+.0f} ms per {window:.0f} s = {diff / window / 10:+.3f} % of one core")
PY

rm -rf "$repo/.dev/measure" 2>/dev/null || true

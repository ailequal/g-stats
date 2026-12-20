#!/usr/bin/env bash
# Captures a snapshot of the /proc and /sys files g-stats reads, for use as test fixtures.
#
# Usage: scripts/capture-fixtures.sh <machine-name>
#   e.g. scripts/capture-fixtures.sh amd-desktop
#
# Files land in crates/core/tests/fixtures/<machine-name>/ with their original layout
# (proc/stat, sys/devices/...). Symlinks under /sys are stored as regular files.
#
# Privacy: only files listed below are copied, and network files are anonymized: IPv4
# addresses in /proc/net/route become 192.0.2.0/24 (TEST-NET-1) and IPv6 addresses other than
# the all-zero default become 2001:db8:: (documentation prefix). Interface names and byte
# counters are kept. Review the diff before committing anyway.
set -euo pipefail

name="${1:?usage: $0 <machine-name>}"
repo="$(cd "$(dirname "$0")/.." && pwd)"
dest="$repo/crates/core/tests/fixtures/$name"

copy() {
    local src="$1"
    [[ -r "$src" ]] || return 0
    mkdir -p "$dest$(dirname "$src")"
    cat "$src" >"$dest$src" 2>/dev/null || rm -f "$dest$src"
}

rm -rf "$dest"

# CPU
copy /proc/stat
copy /proc/loadavg
copy /proc/uptime
copy /sys/devices/system/cpu/online
for cpu in /sys/devices/system/cpu/cpu[0-9]*; do
    copy "$cpu/topology/thread_siblings_list"
    copy "$cpu/topology/core_id"
    copy "$cpu/cpufreq/scaling_cur_freq"
done

# Memory
copy /proc/meminfo
copy /proc/pressure/cpu
copy /proc/pressure/memory

# Sensors
for hwmon in /sys/class/hwmon/hwmon*; do
    copy "$hwmon/name"
    for f in "$hwmon"/temp*_input "$hwmon"/temp*_label "$hwmon"/fan*_input; do
        [[ -e "$f" ]] && copy "$f"
    done
done

# Network
for f in /proc/net/dev /proc/net/route /proc/net/ipv6_route /proc/net/wireless; do
    copy "$f"
done
"$repo/scripts/python.sh" "$repo/scripts/anonymize-net-fixtures.py" "$dest/proc/net"

# A second /proc/stat one second later, for rate computations.
sleep 1
cat /proc/stat >"$dest/proc/stat.next"

echo "Captured $(find "$dest" -type f | wc -l) files into ${dest#"$repo"/}"

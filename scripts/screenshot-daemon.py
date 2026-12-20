"""Runs the real g-stats-daemon and hides private values in its output, for the README
screenshot (scripts/readme-screenshot.sh).

Everything the daemon measures passes through unchanged (usage, memory, rates, temperatures,
fans, the process figures), except what would identify the machine or its user:

- the IP addresses become documentation addresses (192.0.2.20, RFC 5737; no IPv6);
- the process names become common GNOME applications, in the same order, with typical
  group sizes;
- the network interface is called `wlp2s0`, as in the docs.

Commands from the extension go to the daemon unchanged, and closing stdin stops both, as
with the daemon alone.

Usage: scripts/python.sh scripts/screenshot-daemon.py <real-daemon> [daemon args...]
"""

import json
import subprocess
import sys
import threading

# Names by rank, with how many processes each group counts (1: shown without a count).
BY_CPU = [("firefox", 14), ("gnome-shell", 1), ("code", 9), ("gnome-terminal-server", 1)]
BY_MEMORY = [("firefox", 14), ("code", 9), ("gnome-shell", 1), ("nautilus", 1)]


def scrub(message):
    if message.get("type") != "sample":
        return message
    network = message.get("network")
    if network and network.get("interface"):
        network["interface"] = "wlp2s0"
    detail = message.get("detail") or {}
    if detail.get("network"):
        detail["network"]["ipv4"] = "192.0.2.20"
        detail["network"]["ipv6"] = None
    processes = detail.get("processes")
    if processes:
        for rows, names in ((processes["by_cpu"], BY_CPU), (processes["by_memory"], BY_MEMORY)):
            for i, row in enumerate(rows):
                row["name"], row["count"] = names[i % len(names)]
                row["pid"] = 1000 + i
    return message


def main() -> int:
    daemon = subprocess.Popen(
        sys.argv[1:], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1
    )

    def forward_commands():
        for line in sys.stdin:
            daemon.stdin.write(line)
            daemon.stdin.flush()
        daemon.stdin.close()

    threading.Thread(target=forward_commands, daemon=True).start()
    for line in daemon.stdout:
        sys.stdout.write(json.dumps(scrub(json.loads(line)), separators=(",", ":")) + "\n")
        sys.stdout.flush()
    return daemon.wait()


if __name__ == "__main__":
    sys.exit(main())

"""Anonymizes captured routing tables in a fixture directory, in place.

- /proc/net/route: Destination and Gateway are little-endian hex IPv4 addresses. Non-zero
  values are mapped into 192.0.2.0/24 (TEST-NET-1, RFC 5737), keeping the last octet.
- /proc/net/ipv6_route: every non-zero address (destination, source, next hop) becomes
  2001:db8::xx (documentation prefix, RFC 3849), keeping the last byte.

All-zero values (default routes, "no gateway") are kept, since the parsers depend on them.
Interface names, flags, metrics and prefix lengths are kept as well.

Usage: scripts/python.sh scripts/anonymize-net-fixtures.py <fixture>/proc/net
"""
import sys
from pathlib import Path

net = Path(sys.argv[1])

route = net / "route"
if route.exists():
    lines = route.read_text().splitlines()
    out = [lines[0]]
    for line in lines[1:]:
        fields = line.split("\t")
        for i in (1, 2):
            value = fields[i].strip() if len(fields) > i else ""
            if value.strip("0"):
                last_octet = int(value, 16) >> 24
                fields[i] = f"{last_octet:02X}0200C0"
        out.append("\t".join(fields))
    route.write_text("\n".join(out) + "\n")

ipv6 = net / "ipv6_route"
if ipv6.exists():
    out = []
    for line in ipv6.read_text().splitlines():
        fields = line.split()
        for i in (0, 2, 4):
            if len(fields) > i and fields[i].strip("0"):
                fields[i] = "20010db8" + "0" * 22 + fields[i][-2:]
        out.append(" ".join(fields))
    ipv6.write_text("\n".join(out) + "\n")

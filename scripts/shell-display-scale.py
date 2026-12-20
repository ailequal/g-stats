"""Sets the display scale of a *test* GNOME Shell (used by scripts/smoke-test.sh).

Applies the scale to the single monitor through Mutter's DisplayConfig D-Bus interface, as
GNOME Settings does, temporarily (nothing is saved to monitors.xml). Fractional scales need
`scale-monitor-framebuffer`, which Ubuntu enables by default, so the sandbox has it too.
Run it only on the private bus of a throwaway test session (dbus-run-session): on a real
session it would change your real display.

Prints the logical size of the monitor after the change, such as `1536x864`.

Usage: scripts/python.sh scripts/shell-display-scale.py <scale>     e.g. 1.25, 1.5, 2
"""

import asyncio
import sys

from dbus_fast import BusType, Message, MessageType, unpack_variants
from dbus_fast.aio import MessageBus

BUS_NAME = "org.gnome.Mutter.DisplayConfig"
PATH = "/org/gnome/Mutter/DisplayConfig"
TEMPORARY = 1


async def call(bus, member, signature="", body=()):
    reply = await bus.call(
        Message(destination=BUS_NAME, path=PATH, interface=BUS_NAME, member=member,
                signature=signature, body=list(body))
    )
    if reply.message_type == MessageType.ERROR:
        raise RuntimeError(f"{member}: {reply.error_name}: {reply.body}")
    return unpack_variants(reply.body)


async def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__.strip().splitlines()[-1], file=sys.stderr)
        return 2
    wanted = float(sys.argv[1])
    bus = await MessageBus(bus_type=BusType.SESSION).connect()
    serial, monitors, _logical, _props = await call(bus, "GetCurrentState")
    if len(monitors) != 1:
        print(f"expected one monitor, found {len(monitors)}", file=sys.stderr)
        return 1
    (connector, *_), modes, _ = monitors[0]
    mode = next((m for m in modes if m[6].get("is-current")), modes[0])
    mode_id, width, height, _rate, _preferred, scales, _ = mode
    # Supported scales are exact fractions of the mode (1.2500000476837158...): pick the
    # nearest one.
    scale = min(scales, key=lambda s: abs(s - wanted))
    if abs(scale - wanted) > 0.01:
        print(f"scale {wanted} not supported; supported: {scales}", file=sys.stderr)
        return 1
    await call(
        bus,
        "ApplyMonitorsConfig",
        "uua(iiduba(ssa{sv}))a{sv}",
        (serial, TEMPORARY, [[0, 0, scale, 0, True, [[connector, mode_id, {}]]]], {}),
    )
    print(f"{round(width / scale)}x{round(height / scale)}")
    return 0


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))

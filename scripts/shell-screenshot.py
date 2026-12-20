"""Saves a screenshot of an area of a *test* GNOME Shell (smoke and battery tests).

GNOME Shell only accepts screenshot requests from the owners of a few well-known bus names
(GNOME 50: the media-keys daemon and the GNOME portal). This script claims one of them,
which is only possible on the private bus of a throwaway test session started with
dbus-run-session; on a real session the name is already owned, and the script stops.

Usage: scripts/python.sh scripts/shell-screenshot.py <output.png> [x y width height]
"""

import asyncio
import sys

from dbus_fast import BusType, Message, MessageType, NameFlag, RequestNameReply
from dbus_fast.aio import MessageBus

ALLOWED_NAME = "org.gnome.SettingsDaemon.MediaKeys"


async def main() -> int:
    out = sys.argv[1]
    x, y, w, h = (int(v) for v in sys.argv[2:6]) if len(sys.argv) >= 6 else (0, 0, 1920, 48)
    bus = await MessageBus(bus_type=BusType.SESSION).connect()
    reply = await bus.request_name(ALLOWED_NAME, NameFlag.DO_NOT_QUEUE)
    if reply != RequestNameReply.PRIMARY_OWNER:
        print(f"screenshot failed: {ALLOWED_NAME} is taken (not a test session?)", file=sys.stderr)
        return 1
    # The shell learns about the new owner asynchronously; give the signal time to arrive.
    await asyncio.sleep(0.5)
    reply = await asyncio.wait_for(
        bus.call(
            Message(
                destination="org.gnome.Shell.Screenshot",
                path="/org/gnome/Shell/Screenshot",
                interface="org.gnome.Shell.Screenshot",
                member="ScreenshotArea",
                signature="iiiibs",
                body=[x, y, w, h, False, out],
            )
        ),
        timeout=5,
    )
    if reply.message_type == MessageType.ERROR:
        print(f"screenshot failed: {reply.error_name}: {reply.body}", file=sys.stderr)
        return 1
    ok, path = reply.body
    print(f"screenshot: {path}" if ok else "screenshot failed")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))

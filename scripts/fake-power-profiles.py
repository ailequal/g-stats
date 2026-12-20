"""A fake power-profiles-daemon for headless tests (scripts/power-saver-test.sh).

Owns org.freedesktop.UPower.PowerProfiles on the *session* bus of a test session and
exports the part of the real interface g-stats reads: the ActiveProfile property, writable
through org.freedesktop.DBus.Properties.Set (as GNOME's Power Mode menu does), with
PropertiesChanged signals. The extension is pointed at it by the test hook
G_STATS_TEST_POWER_PROFILES_BUS=session. It never touches the system bus.

Usage: scripts/python.sh scripts/fake-power-profiles.py [initial-profile]   (runs until killed)
"""

import asyncio
import sys

from dbus_fast import BusType, DBusError, ErrorType, NameFlag, RequestNameReply
from dbus_fast.aio import MessageBus
from dbus_fast.service import ServiceInterface, dbus_property

BUS_NAME = "org.freedesktop.UPower.PowerProfiles"
OBJECT_PATH = "/org/freedesktop/UPower/PowerProfiles"
INTERFACE = "org.freedesktop.UPower.PowerProfiles"
PROFILES = ("power-saver", "balanced", "performance")


class PowerProfiles(ServiceInterface):
    def __init__(self, profile):
        super().__init__(INTERFACE)
        self.profile = profile

    @dbus_property()
    def ActiveProfile(self) -> "s":
        return self.profile

    @ActiveProfile.setter
    def ActiveProfile(self, profile: "s"):
        if profile not in PROFILES:
            raise DBusError(ErrorType.INVALID_ARGS, f"unknown profile: {profile}")
        self.profile = profile
        self.emit_properties_changed({"ActiveProfile": profile})
        print(f"fake power-profiles: {profile}", flush=True)


async def main() -> int:
    bus = await MessageBus(bus_type=BusType.SESSION).connect()
    bus.export(OBJECT_PATH, PowerProfiles(sys.argv[1] if len(sys.argv) > 1 else "balanced"))
    if await bus.request_name(BUS_NAME, NameFlag.DO_NOT_QUEUE) != RequestNameReply.PRIMARY_OWNER:
        print("fake power-profiles: could not own the bus name", file=sys.stderr, flush=True)
        return 1
    await bus.wait_for_disconnect()
    return 0


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))

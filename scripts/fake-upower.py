"""A fake UPower for headless tests (scripts/battery-test.sh).

Owns org.freedesktop.UPower on the *session* bus of a test session and exports the part of
the real API g-stats reads:

- /org/freedesktop/UPower (org.freedesktop.UPower): EnumerateDevices(), DeviceAdded and
  DeviceRemoved signals;
- /org/freedesktop/UPower/devices/DisplayDevice and one object per device
  (org.freedesktop.UPower.Device): read-only properties, with PropertiesChanged signals.

It starts like the reference ThinkPad on battery: BAT0 discharging at 10.694 W, plus a
wireless mouse battery that must be ignored. A control interface, org.gstats.FakeUPower on
/org/gstats/FakeUPower, lets the test change things:

- Update(o path, a{sv} properties): set properties of a device (or DisplayDevice);
- AddDevice(o path, a{sv} properties): add a device and emit DeviceAdded;
- RemoveDevice(o path): remove a device and emit DeviceRemoved.

The extension is pointed at it by the test hook G_STATS_TEST_UPOWER_BUS=session. It never
touches the system bus.

Usage: scripts/python.sh scripts/fake-upower.py [--no-battery]   (runs until killed)
"""

import asyncio
import sys

from dbus_fast import BusType, DBusError, NameFlag, PropertyAccess, RequestNameReply
from dbus_fast.aio import MessageBus
from dbus_fast.service import ServiceInterface, dbus_method, dbus_property, dbus_signal

BUS_NAME = "org.freedesktop.UPower"
MANAGER_PATH = "/org/freedesktop/UPower"
DEVICES = "/org/freedesktop/UPower/devices/"
DISPLAY_PATH = DEVICES + "DisplayDevice"
CONTROL_PATH = "/org/gstats/FakeUPower"

# Property name -> D-Bus type, for the properties the fake serves.
TYPES = {
    "NativePath": "s",
    "Type": "u",
    "PowerSupply": "b",
    "IsPresent": "b",
    "State": "u",
    "Percentage": "d",
    "Energy": "d",
    "EnergyFull": "d",
    "EnergyFullDesign": "d",
    "EnergyRate": "d",
    "TimeToEmpty": "x",
    "TimeToFull": "x",
    "ChargeCycles": "i",
    "Capacity": "d",
}

BAT0 = {
    "NativePath": "BAT0", "Type": 2, "PowerSupply": True, "IsPresent": True, "State": 2,
    "Percentage": 61.0, "Energy": 27.93, "EnergyFull": 45.69, "EnergyFullDesign": 57.02,
    "EnergyRate": 10.694, "TimeToEmpty": 9402, "TimeToFull": 0, "ChargeCycles": 313,
    "Capacity": 80.13,
}
MOUSE = {
    "NativePath": "hidpp_battery_1", "Type": 5, "PowerSupply": False, "IsPresent": True,
    "State": 2, "Percentage": 55.0, "Energy": 0.0, "EnergyFull": 0.0, "EnergyFullDesign": 0.0,
    "EnergyRate": 0.0, "TimeToEmpty": 0, "TimeToFull": 0, "ChargeCycles": -1, "Capacity": 0.0,
}
DISPLAY_KEYS = ("Type", "IsPresent", "State", "Percentage", "Energy", "EnergyFull",
                "EnergyRate", "TimeToEmpty", "TimeToFull")


class DeviceBase(ServiceInterface):
    """org.freedesktop.UPower.Device; device_class() adds its read-only properties."""

    def __init__(self, values):
        super().__init__("org.freedesktop.UPower.Device")
        self.values = values

    def update(self, changed):
        self.values.update(changed)
        self.emit_properties_changed(changed)


def read_only_property(name, signature):
    def getter(self):
        return self.values[name]

    getter.__name__ = name
    getter.__annotations__ = {"return": signature}
    return dbus_property(access=PropertyAccess.READ)(getter)


def device_class(class_name, names):
    return type(class_name, (DeviceBase,), {n: read_only_property(n, TYPES[n]) for n in names})


# A battery or a mouse has every property of TYPES; the DisplayDevice only DISPLAY_KEYS.
Device = device_class("Device", TYPES)
DisplayDevice = device_class("DisplayDevice", DISPLAY_KEYS)


class Manager(ServiceInterface):
    def __init__(self, devices):
        super().__init__("org.freedesktop.UPower")
        self.devices = devices

    @dbus_method()
    def EnumerateDevices(self) -> "ao":
        return list(self.devices)

    @dbus_method()
    def GetDisplayDevice(self) -> "o":
        return DISPLAY_PATH

    @dbus_signal()
    def DeviceAdded(self, path) -> "o":
        return path

    @dbus_signal()
    def DeviceRemoved(self, path) -> "o":
        return path


class Control(ServiceInterface):
    def __init__(self, bus, manager, display):
        super().__init__("org.gstats.FakeUPower")
        self.bus = bus
        self.manager = manager
        self.display = display

    @dbus_method()
    def Update(self, path: "o", changed: "a{sv}"):
        device = self.display if path == DISPLAY_PATH else self.manager.devices.get(path)
        if device is None:
            raise DBusError("org.gstats.FakeUPower.NoSuchDevice", path)
        device.update({key: variant.value for key, variant in changed.items()})
        print(f"fake upower: Update {path}", flush=True)

    @dbus_method()
    def AddDevice(self, path: "o", values: "a{sv}"):
        device = Device({**MOUSE, **{key: variant.value for key, variant in values.items()}})
        self.manager.devices[path] = device
        self.bus.export(path, device)
        self.manager.DeviceAdded(path)
        print(f"fake upower: AddDevice {path}", flush=True)

    @dbus_method()
    def RemoveDevice(self, path: "o"):
        device = self.manager.devices.pop(path, None)
        if device is not None:
            self.bus.unexport(path, device)
        self.manager.DeviceRemoved(path)
        print(f"fake upower: RemoveDevice {path}", flush=True)


async def main() -> int:
    no_battery = "--no-battery" in sys.argv[1:]
    devices = {}
    if not no_battery:
        devices[DEVICES + "battery_BAT0"] = Device(dict(BAT0))
    devices[DEVICES + "battery_hidpp_battery_1"] = Device(dict(MOUSE))
    display_values = {key: BAT0.get(key, 0) for key in DISPLAY_KEYS}
    if no_battery:
        display_values.update(Type=0, IsPresent=False, State=0, Percentage=0.0,
                              EnergyRate=0.0, TimeToEmpty=0)
    display = DisplayDevice(display_values)

    bus = await MessageBus(bus_type=BusType.SESSION).connect()
    manager = Manager(devices)
    bus.export(MANAGER_PATH, manager)
    bus.export(CONTROL_PATH, Control(bus, manager, display))
    bus.export(DISPLAY_PATH, display)
    for path, device in devices.items():
        bus.export(path, device)
    # Objects first, then the name: clients that wait for the name find everything in place.
    if await bus.request_name(BUS_NAME, NameFlag.DO_NOT_QUEUE) != RequestNameReply.PRIMARY_OWNER:
        print("fake upower: could not own the bus name", file=sys.stderr, flush=True)
        return 1
    await bus.wait_for_disconnect()
    return 0


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))

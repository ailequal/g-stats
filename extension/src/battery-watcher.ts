// Follows the laptop battery through UPower, the service behind GNOME's battery icon, on the
// system bus (see util/battery.ts for why not /sys/class/power_supply):
//
// - DisplayDevice (/org/freedesktop/UPower/devices/DisplayDevice): all system batteries
//   combined: state, level, watts and time left, as GNOME Shell's own indicator reads them.
// - Each system battery (type Battery with PowerSupply set, which leaves out mice and
//   keyboards): capacity when full and when new (health), and charge cycles.
//
// Push-based: UPower signals property changes (about every 30 s on battery) and devices
// coming and going; nothing is polled. Without UPower there is simply no battery info.

import Gio from 'gi://Gio';
import type GLib from 'gi://GLib';

import {
  type BatteryDevice,
  type BatteryInfo,
  batteryInfo,
  type DisplayDevice,
  UP_TYPE_BATTERY,
} from './util/battery.ts';

const BUS_NAME = 'org.freedesktop.UPower';
const MANAGER_PATH = '/org/freedesktop/UPower';
const MANAGER_INTERFACE = 'org.freedesktop.UPower';
const DISPLAY_PATH = '/org/freedesktop/UPower/devices/DisplayDevice';
const DEVICE_INTERFACE = 'org.freedesktop.UPower.Device';

/**
 * Test hook: when this variable is `session`, UPower is looked up on the session bus, where
 * scripts/battery-test.sh runs a fake one. It is never set in a normal session.
 */
export const TEST_BUS_ENV = 'G_STATS_TEST_UPOWER_BUS';

function cached(proxy: Gio.DBusProxy, name: string): unknown {
  const value: GLib.Variant | null = proxy.get_cached_property(name);
  return value ? value.unpack() : undefined;
}

const num = (proxy: Gio.DBusProxy, name: string): number => {
  const v = cached(proxy, name);
  return typeof v === 'number' ? v : 0;
};

export class BatteryWatcher {
  private readonly onChange: (info: BatteryInfo | null) => void;
  private cancellable: Gio.Cancellable | null = new Gio.Cancellable();
  private bus = Gio.BusType.SYSTEM;
  private manager: Gio.DBusProxy | null = null;
  private display: Gio.DBusProxy | null = null;
  /** System batteries by object path. */
  private batteries = new Map<string, Gio.DBusProxy>();
  /** Bumped by every device refresh, so a slow, older refresh cannot win. */
  private refreshGeneration = 0;
  private shownKey = '';

  /** `onChange` is called with the new info (`null`: no battery), only when it changes. */
  constructor(onChange: (info: BatteryInfo | null) => void) {
    this.onChange = onChange;
  }

  start(testBus: string | null): void {
    this.bus = testBus === 'session' ? Gio.BusType.SESSION : Gio.BusType.SYSTEM;
    this.proxy(MANAGER_PATH, MANAGER_INTERFACE, (proxy) => {
      this.manager = proxy;
      proxy.connectObject(
        'g-signal',
        (_p: Gio.DBusProxy, _sender: string | null, signal: string) => {
          if (signal === 'DeviceAdded' || signal === 'DeviceRemoved') this.refreshDevices();
        },
        'notify::g-name-owner',
        () => this.refreshDevices(),
        this,
      );
      this.refreshDevices();
    });
    this.proxy(DISPLAY_PATH, DEVICE_INTERFACE, (proxy) => {
      this.display = proxy;
      proxy.connectObject(
        'g-properties-changed',
        () => this.emit(),
        'notify::g-name-owner',
        () => this.emit(),
        this,
      );
      this.emit();
    });
  }

  stop(): void {
    this.cancellable?.cancel();
    this.cancellable = null;
    for (const proxy of [this.manager, this.display, ...this.batteries.values()]) {
      proxy?.disconnectObject(this);
    }
    this.manager = null;
    this.display = null;
    this.batteries.clear();
  }

  /**
   * Creates a proxy asynchronously. Neither callback runs after stop(); `failed` runs when
   * the proxy cannot be created.
   */
  private proxy(
    path: string,
    iface: string,
    ready: (proxy: Gio.DBusProxy) => void,
    failed: () => void = () => {},
  ): void {
    Gio.DBusProxy.new_for_bus(
      this.bus,
      Gio.DBusProxyFlags.DO_NOT_AUTO_START | Gio.DBusProxyFlags.GET_INVALIDATED_PROPERTIES,
      null,
      BUS_NAME,
      path,
      iface,
      this.cancellable,
      (_source, result) => {
        let proxy: Gio.DBusProxy;
        try {
          proxy = Gio.DBusProxy.new_for_bus_finish(result);
        } catch (error) {
          if (this.cancellable && !this.cancellable.is_cancelled()) {
            console.warn(`[g-stats] battery: UPower unavailable: ${String(error)}`);
            failed();
          }
          return;
        }
        if (this.cancellable && !this.cancellable.is_cancelled()) ready(proxy);
      },
    );
  }

  /** Lists UPower's devices again and keeps a proxy for each system battery. */
  private refreshDevices(): void {
    const manager = this.manager;
    if (!manager || !this.cancellable) return;
    const generation = ++this.refreshGeneration;
    if (manager.g_name_owner === null) {
      this.setBatteries(new Map());
      return;
    }
    manager.call(
      'EnumerateDevices',
      null,
      Gio.DBusCallFlags.NONE,
      -1,
      this.cancellable,
      (_source, result) => {
        let paths: string[];
        try {
          paths = (manager.call_finish(result).deep_unpack() as [string[]])[0];
        } catch (error) {
          if (this.cancellable && !this.cancellable.is_cancelled()) {
            console.warn(`[g-stats] battery: could not list devices: ${String(error)}`);
          }
          return;
        }
        const found = new Map<string, Gio.DBusProxy>();
        let pending = paths.length;
        const done = () => {
          if (--pending === 0 && generation === this.refreshGeneration) this.setBatteries(found);
        };
        if (pending === 0) {
          this.setBatteries(found);
          return;
        }
        for (const path of paths) {
          const known = this.batteries.get(path);
          if (known) {
            found.set(path, known);
            done();
            continue;
          }
          this.proxy(
            path,
            DEVICE_INTERFACE,
            (proxy) => {
              const system = cached(proxy, 'PowerSupply') === true;
              if (num(proxy, 'Type') === UP_TYPE_BATTERY && system) found.set(path, proxy);
              done();
            },
            done,
          );
        }
      },
    );
  }

  private setBatteries(found: Map<string, Gio.DBusProxy>): void {
    for (const [path, proxy] of this.batteries) {
      if (!found.has(path)) proxy.disconnectObject(this);
    }
    for (const [path, proxy] of found) {
      if (!this.batteries.has(path)) {
        proxy.connectObject('g-properties-changed', () => this.emit(), this);
      }
    }
    this.batteries = found;
    this.emit();
  }

  private emit(): void {
    const display = this.display;
    let info: BatteryInfo | null = null;
    if (display && display.g_name_owner !== null) {
      const device: DisplayDevice = {
        isPresent: cached(display, 'IsPresent') === true,
        type: num(display, 'Type'),
        state: num(display, 'State'),
        percentage: num(display, 'Percentage'),
        energyRate: num(display, 'EnergyRate'),
        timeToEmpty: num(display, 'TimeToEmpty'),
        timeToFull: num(display, 'TimeToFull'),
      };
      const batteries: BatteryDevice[] = [...this.batteries.values()].map((p) => ({
        energyFull: num(p, 'EnergyFull'),
        energyFullDesign: num(p, 'EnergyFullDesign'),
        chargeCycles: num(p, 'ChargeCycles'),
      }));
      info = batteryInfo(device, batteries);
    }
    const key = JSON.stringify(info);
    if (key !== this.shownKey) {
      this.shownKey = key;
      this.onChange(info);
    }
  }
}

// Watches GNOME's power mode (Quick Settings > Power Mode), the way GNOME Shell's own menu
// does (ui/status/powerProfiles.js): through power-profiles-daemon's D-Bus interface on the
// system bus. Reports only whether the mode is "Power Saver".
//
// Everything is asynchronous: creating the proxy, loading its properties and following
// their changes never block the shell. Without power-profiles-daemon (not installed, or
// stopped) the proxy has no owner and the mode counts as not power saver.

import Gio from 'gi://Gio';
import type GLib from 'gi://GLib';

const BUS_NAME = 'org.freedesktop.UPower.PowerProfiles';
const OBJECT_PATH = '/org/freedesktop/UPower/PowerProfiles';
const INTERFACE = 'org.freedesktop.UPower.PowerProfiles';
const POWER_SAVER = 'power-saver';

/**
 * Test hook: when this variable is `session`, the watcher uses the session bus instead of
 * the system bus, so the headless test (scripts/power-saver-test.sh) can run a fake
 * power-profiles-daemon on its private bus. It is never set in a normal session.
 */
export const TEST_BUS_ENV = 'G_STATS_TEST_POWER_PROFILES_BUS';

export class PowerProfileWatcher {
  private proxy: Gio.DBusProxy | null = null;
  private cancellable: Gio.Cancellable | null = new Gio.Cancellable();
  private powerSaver = false;
  private readonly onChange: (powerSaver: boolean) => void;

  /** `onChange` is called with the new state, and only when it changes. */
  constructor(onChange: (powerSaver: boolean) => void) {
    this.onChange = onChange;
  }

  /** Starts watching; the first state arrives asynchronously if it is "Power Saver". */
  start(testBus: string | null): void {
    const bus = testBus === 'session' ? Gio.BusType.SESSION : Gio.BusType.SYSTEM;
    Gio.DBusProxy.new_for_bus(
      bus,
      // Never start the service just to read it; follow it if it starts later.
      Gio.DBusProxyFlags.DO_NOT_AUTO_START | Gio.DBusProxyFlags.GET_INVALIDATED_PROPERTIES,
      null,
      BUS_NAME,
      OBJECT_PATH,
      INTERFACE,
      this.cancellable,
      (_source, result) => {
        let proxy: Gio.DBusProxy;
        try {
          proxy = Gio.DBusProxy.new_for_bus_finish(result);
        } catch (error) {
          // Cancelled by stop(), or no system bus: stay "not power saver".
          if (this.cancellable && !this.cancellable.is_cancelled()) {
            console.warn(`[g-stats] power mode unavailable: ${String(error)}`);
          }
          return;
        }
        if (!this.cancellable || this.cancellable.is_cancelled()) {
          return;
        }
        this.proxy = proxy;
        proxy.connectObject(
          'g-properties-changed',
          () => this.sync(),
          'notify::g-name-owner',
          () => this.sync(),
          this,
        );
        this.sync();
      },
    );
  }

  stop(): void {
    this.cancellable?.cancel();
    this.cancellable = null;
    this.proxy?.disconnectObject(this);
    this.proxy = null;
  }

  private sync(): void {
    const proxy = this.proxy;
    if (!proxy) {
      return;
    }
    const value: GLib.Variant | null = proxy.get_cached_property('ActiveProfile');
    // No owner: the service is not running, whatever the cache still holds.
    const powerSaver = proxy.g_name_owner !== null && value?.unpack() === POWER_SAVER;
    if (powerSaver !== this.powerSaver) {
      this.powerSaver = powerSaver;
      this.onChange(powerSaver);
    }
  }
}

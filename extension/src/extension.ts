// Entry point loaded by GNOME Shell. Keeps enable()/disable() symmetric: everything created
// in enable() is destroyed in disable(), as the GNOME review guidelines require.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';

import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import { DaemonClient } from './daemon/client.ts';
import type { PanelConfig } from './generated/PanelConfig.ts';
import { BatteryWatcher, TEST_BUS_ENV as TEST_UPOWER_BUS_ENV } from './battery-watcher.ts';
import { PowerProfileWatcher, TEST_BUS_ENV } from './power-profile.ts';
import { type BatteryInfo, widgetText } from './util/battery.ts';
import type { DropdownActions } from './ui/dropdown/dropdown.ts';
import { Indicator } from './ui/indicator.ts';

/**
 * Desktop file ids of system monitor apps, in order of preference: GNOME System Monitor
 * (current and older id), then Resources, which Ubuntu 26.04 installs by default instead.
 */
const SYSTEM_MONITOR_IDS = [
  'org.gnome.SystemMonitor.desktop',
  'gnome-system-monitor.desktop',
  'net.nokyan.Resources.desktop',
];

/**
 * Test hook: when this variable is set in gnome-shell's environment, the dropdown opens
 * by itself a moment after start-up, so `scripts/smoke-test.sh` can take a screenshot of it
 * in a headless shell. It is never set in a normal session.
 */
const TEST_OPEN_DROPDOWN_ENV = 'G_STATS_TEST_OPEN_DROPDOWN';

export default class GStatsExtension extends Extension {
  private client: DaemonClient | null = null;
  private indicator: Indicator | null = null;
  private placement: string | null = null;
  private testOpenSource = 0;
  private power: PowerProfileWatcher | null = null;
  /** Whether GNOME's power mode is "Power Saver" (the daemon then refreshes less often). */
  private powerSaver = false;
  private batteryWatcher: BatteryWatcher | null = null;
  /** The last battery info from UPower, re-applied when the indicator is rebuilt. */
  private battery: BatteryInfo | null = null;
  /** The daemon's last `interval` message, re-applied when the indicator is rebuilt. */
  private intervalMs: number | null = null;

  override enable(): void {
    // Routine lines are debug messages, so a normal session (each unlock enables the
    // extension again) leaves nothing in the journal; changes and problems are logged.
    // The module's own URL: shows which build is running (see dev-loader.ts).
    console.debug(`[g-stats] enabled: ${import.meta.url}`);
    this.client = new DaemonClient(`${this.path}/bin/g-stats-daemon`, {
      onMessage: (message) => {
        switch (message.type) {
          case 'hello':
            console.debug(`[g-stats] daemon ${message.version} started`);
            // A (re)started daemon knows nothing yet: tell it the current state.
            if (this.powerSaver) {
              this.client?.send({ type: 'set_power_saver', enabled: true });
            }
            if (this.indicator?.isDropdownOpen) {
              this.client?.send({ type: 'set_detail', enabled: true });
            }
            break;
          case 'interval':
            this.intervalMs = message.interval_ms;
            this.indicator?.setInterval(message.interval_ms);
            break;
          case 'config':
            this.place(message.config.panel);
            this.indicator?.applyConfig(message.config);
            // A clean (re)load clears a previous configuration error.
            this.indicator?.showError(null);
            for (const warning of message.warnings) {
              console.warn(`[g-stats] config: ${warning}`);
            }
            break;
          case 'sample':
            this.indicator?.showSample(message);
            break;
          case 'config_file':
            this.openFile(message.path);
            break;
          case 'error':
            console.warn(`[g-stats] ${message.message}`);
            this.indicator?.showError(message.message);
            break;
        }
      },
      onStatus: (status) => {
        // Without a daemon there is no config message; show the problem at the default spot
        // right away instead of staying invisible during the restart backoff.
        if ((status.state === 'restarting' || status.state === 'failed') && !this.indicator) {
          this.place({ box: 'right', position: 0, widgets: [], style: 'gnome' });
        }
        this.indicator?.setStatus(status);
      },
    });
    this.client.start();

    this.powerSaver = false;
    this.power = new PowerProfileWatcher((powerSaver) => {
      this.powerSaver = powerSaver;
      console.log(`[g-stats] power mode: ${powerSaver ? 'power saver' : 'not power saver'}`);
      this.client?.send({ type: 'set_power_saver', enabled: powerSaver });
    });
    this.power.start(GLib.getenv(TEST_BUS_ENV));

    this.battery = null;
    let loggedState: string | null = null;
    this.batteryWatcher = new BatteryWatcher((info) => {
      this.battery = info;
      this.indicator?.showBattery(info);
      // Logged when the state changes (plugged in, unplugged...), not on every new reading;
      // the first reading after enabling is a debug message.
      const state = info ? info.state : 'none';
      if (state !== loggedState) {
        const text = widgetText(info);
        const line = `[g-stats] battery: ${state}${text ? ` (${text})` : ''}`;
        if (loggedState === null) {
          console.debug(line);
        } else {
          console.log(line);
        }
        loggedState = state;
      }
    });
    this.batteryWatcher.start(GLib.getenv(TEST_UPOWER_BUS_ENV));
  }

  override disable(): void {
    if (this.testOpenSource) {
      GLib.source_remove(this.testOpenSource);
      this.testOpenSource = 0;
    }
    this.power?.stop();
    this.power = null;
    this.batteryWatcher?.stop();
    this.batteryWatcher = null;
    this.client?.stop();
    this.client = null;
    this.indicator?.destroy();
    this.indicator = null;
    this.placement = null;
    this.intervalMs = null;
  }

  /**
   * Adds the indicator to the top bar, or moves it when the configured place changed.
   * Placement waits for the first config message (a few milliseconds after start-up) so the
   * button never jumps from a default spot to the configured one.
   */
  private place(panel: PanelConfig): void {
    const key = `${panel.box}:${panel.position}`;
    if (this.indicator && key === this.placement) {
      return;
    }
    const firstPlacement = this.indicator === null;
    if (this.indicator) {
      this.indicator.destroy();
      // If the dropdown was open, its "closed" notification may be lost while the
      // indicator is torn down; make sure the daemon stops the detail readers (a repeated
      // state is ignored by the daemon).
      this.client?.send({ type: 'set_detail', enabled: false });
    }
    const indicator = new Indicator(this.actions(), `${this.path}/icons`);
    indicator.onDetailChanged = (enabled) => this.client?.send({ type: 'set_detail', enabled });
    if (this.intervalMs !== null) {
      indicator.setInterval(this.intervalMs);
    }
    indicator.showBattery(this.battery);
    Main.panel.addToStatusArea(this.uuid, indicator, panel.position, panel.box);
    this.indicator = indicator;
    this.placement = key;

    if (firstPlacement && GLib.getenv(TEST_OPEN_DROPDOWN_ENV)) {
      this.testOpenSource = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, 3, () => {
        this.testOpenSource = 0;
        this.indicator?.openDropdown();
        return GLib.SOURCE_REMOVE;
      });
    }
  }

  private actions(): DropdownActions {
    const appSystem = Shell.AppSystem.get_default();
    const monitor = SYSTEM_MONITOR_IDS.map((id) => appSystem.lookup_app(id)).find((app) => app);
    return {
      openSystemMonitor: monitor ? () => monitor.activate() : null,
      // The daemon creates the file if needed and answers with `config_file`.
      editConfig: () => this.client?.send({ type: 'ensure_config_file' }),
    };
  }

  /** Opens a file with the default application for its type (asynchronously). */
  private openFile(path: string): void {
    const uri = Gio.File.new_for_path(path).get_uri();
    const context = global.create_app_launch_context(0, -1);
    Gio.AppInfo.launch_default_for_uri_async(uri, context, null, (_source, result) => {
      try {
        Gio.AppInfo.launch_default_for_uri_finish(result);
      } catch (error) {
        console.warn(`[g-stats] could not open ${path}: ${String(error)}`);
        this.indicator?.showError(`Could not open ${path}`);
      }
    });
  }
}

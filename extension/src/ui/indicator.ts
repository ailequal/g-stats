// The single top bar button: holds the widgets (in the configured order) and owns the
// dropdown. See docs/ui.md and docs/decisions.md.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import St from 'gi://St';

import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

import type { DaemonStatus } from '../daemon/client.ts';
import type { Config } from '../generated/Config.ts';
import type { PanelStyle } from '../generated/PanelStyle.ts';
import type { Sample } from '../generated/Sample.ts';
import type { TemperatureUnit } from '../generated/TemperatureUnit.ts';
import type { WidgetKind } from '../generated/WidgetKind.ts';
import { type DropdownActions, DropdownView } from './dropdown/dropdown.ts';
import type { BatteryInfo } from '../util/battery.ts';
import { widgetText } from '../util/battery.ts';
import { BarChartWidget } from './widgets/bar-chart.ts';
import { BatteryWidget } from './widgets/battery.ts';
import { type NetworkIcons, NetworkWidget } from './widgets/network.ts';
import { TemperatureWidget } from './widgets/temperature.ts';
import { gtypeName } from '../util/gtype.ts';

/** Opacity of the widgets while their data is stale (daemon restarting). */
const STALE_OPACITY = 110;

/** Icons bundled in the extension's `icons/` folder (independent of the icon theme). */
interface Icons extends NetworkIcons {
  /** Shown when no widget is configured. */
  fallback: Gio.Icon;
  cpu: Gio.Icon;
  memory: Gio.Icon;
}

interface Widgets {
  network?: NetworkWidget;
  memory?: BarChartWidget;
  cpu?: BarChartWidget;
  sensors?: TemperatureWidget;
  battery?: BatteryWidget;
}

export class Indicator extends PanelMenu.Button {
  static {
    GObject.registerClass({ GTypeName: gtypeName('Indicator') }, this);
  }

  private readonly box: St.BoxLayout;
  private readonly dropdown: DropdownView;
  private dropdownOpen = false;
  private lastSample: Sample | null = null;
  private widgets: Widgets = {};
  /** The widget list and style the top bar was built for; `null` until the first config. */
  private widgetsKey: string | null = null;
  private unit: TemperatureUnit = 'celsius';
  private cpuSmoothing = true;
  /** The last battery info (UPower), re-applied to a rebuilt battery widget. */
  private battery: BatteryInfo | null = null;
  private warning: St.Label | null = null;
  /** Called with `true` when the dropdown opens and `false` when it closes. */
  onDetailChanged: ((enabled: boolean) => void) | null = null;

  private readonly icons: Icons;

  /** `iconsDir`: the extension's `icons/` folder. */
  constructor(actions: DropdownActions, iconsDir: string) {
    // The name is what screen readers announce for the button.
    super(0.5, 'g-stats system monitor', false);
    this.add_style_class_name('g-stats-indicator');
    // Loaded once: a file name ending in `-symbolic.svg` makes the shell recolor the icon
    // to the panel text color, like the theme's own symbolic icons.
    const icon = (name: string) =>
      Gio.icon_new_for_string(`${iconsDir}/g-stats-${name}-symbolic.svg`);
    this.icons = {
      fallback: Gio.icon_new_for_string(`${iconsDir}/g-stats-symbolic.svg`),
      cpu: icon('cpu'),
      memory: icon('memory'),
      upload: icon('upload'),
      download: icon('download'),
    };

    this.box = new St.BoxLayout({ style_class: 'g-stats-box', y_align: Clutter.ActorAlign.FILL });
    this.add_child(this.box);

    const menu = this.menu as PopupMenu.PopupMenu;
    const close = (action: () => void) => () => {
      menu.close();
      action();
    };
    this.dropdown = new DropdownView({
      openSystemMonitor: actions.openSystemMonitor && close(actions.openSystemMonitor),
      editConfig: close(actions.editConfig),
    });
    const section = new PopupMenu.PopupMenuSection();
    section.box.add_child(this.dropdown);
    menu.addMenuItem(section);
    menu.connectObject(
      'open-state-changed',
      (_menu: PopupMenu.PopupMenu, open: boolean) => {
        this.dropdownOpen = open;
        // Show what is known right away; the daemon follows up within a moment.
        if (open && this.lastSample) this.dropdown.update(this.lastSample);
        this.onDetailChanged?.(open);
      },
      this,
    );
  }

  /** Applies a (re)loaded configuration: rebuilds the widgets only if their list or style changed. */
  applyConfig(config: Config): void {
    this.unit = config.sensors.unit;
    this.cpuSmoothing = config.cpu.smoothing;
    this.dropdown.applyConfig(config);
    const { widgets, style } = config.panel;
    const key = `${style}:${widgets.join(',')}`;
    if (key !== this.widgetsKey) {
      this.widgetsKey = key;
      this.buildWidgets(widgets, style);
    }
    // After a rebuild too: new widgets start with smoothing off.
    this.widgets.cpu?.setSmoothing(this.cpuSmoothing);
  }

  showSample(sample: Sample): void {
    this.lastSample = sample;
    this.dropdown.record(sample);
    if (this.dropdownOpen) {
      this.dropdown.update(sample);
    }
    const { network, memory, cpu, sensors } = this.widgets;
    if (network && sample.network) {
      network.setRates(sample.network.tx_rate, sample.network.rx_rate);
    }
    if (memory && sample.memory) {
      const { used, total } = sample.memory;
      memory.setValues([total > 0 ? used / total : 0]);
    }
    if (cpu && sample.cpu) {
      cpu.setValues(sample.cpu.cores.length > 0 ? sample.cpu.cores : [sample.cpu.usage]);
    }
    if (sensors && sample.sensors) {
      sensors.setTemperature(sample.sensors.cpu_temp, this.unit);
    }
  }

  /** The refresh interval in effect, in milliseconds (for the dropdown's chart captions). */
  setInterval(intervalMs: number): void {
    this.dropdown.setInterval(intervalMs);
  }

  /** Whether the dropdown is open (the daemon must then be in detail mode). */
  get isDropdownOpen(): boolean {
    return this.dropdownOpen;
  }

  /** Battery figures from UPower (`null`: no battery). Updates rarely (about every 30 s). */
  showBattery(info: BatteryInfo | null): void {
    this.battery = info;
    this.widgets.battery?.setText(widgetText(info));
    this.dropdown.updateBattery(info);
  }

  /** Shows a problem (bad config, failed action) at the top of the dropdown. */
  showError(message: string | null): void {
    this.dropdown.setStatus(message);
  }

  /** Opens the dropdown (used by the test hook in extension.ts). */
  openDropdown(): void {
    (this.menu as PopupMenu.PopupMenu).open();
  }

  setStatus(status: DaemonStatus): void {
    switch (status.state) {
      case 'starting':
        break;
      case 'running':
        this.box.opacity = 255;
        this.setWarning(false);
        this.dropdown.setStatus(null);
        break;
      case 'restarting':
        this.box.opacity = STALE_OPACITY;
        this.dropdown.setStatus(`Data collector ${status.reason}; restarting…`);
        break;
      case 'failed':
        this.box.opacity = STALE_OPACITY;
        this.setWarning(true);
        this.dropdown.setStatus(`Data collector stopped: ${status.reason}`);
        break;
    }
  }

  private buildWidgets(kinds: readonly WidgetKind[], style: PanelStyle): void {
    this.box.destroy_all_children();
    // Style-specific CSS hangs off this class (see stylesheet.css).
    for (const other of ['gnome', 'stats'] satisfies PanelStyle[]) {
      this.box.remove_style_class_name(`g-stats-style-${other}`);
    }
    this.box.add_style_class_name(`g-stats-style-${style}`);
    if (kinds.length === 0) {
      // No widgets configured: an icon keeps the dropdown reachable.
      this.box.add_child(
        new St.Icon({
          gicon: this.icons.fallback,
          style_class: 'system-status-icon',
          y_align: Clutter.ActorAlign.CENTER,
        }),
      );
    }
    const widgets: Widgets = {};
    for (const kind of kinds) {
      switch (kind) {
        case 'network':
          widgets.network = new NetworkWidget(style, this.icons);
          this.box.add_child(widgets.network);
          break;
        case 'memory':
          widgets.memory = new BarChartWidget(style, 'RAM', this.icons.memory);
          this.box.add_child(widgets.memory);
          break;
        case 'cpu':
          widgets.cpu = new BarChartWidget(style, 'CPU', this.icons.cpu);
          this.box.add_child(widgets.cpu);
          break;
        case 'battery':
          widgets.battery = new BatteryWidget();
          widgets.battery.setText(widgetText(this.battery));
          this.box.add_child(widgets.battery);
          break;
        case 'sensors':
          widgets.sensors = new TemperatureWidget();
          this.box.add_child(widgets.sensors);
          break;
      }
    }
    this.widgets = widgets;
  }

  /** A ⚠ sign after the widgets while the daemon is down for good. */
  private setWarning(shown: boolean): void {
    if (shown && !this.warning) {
      this.warning = new St.Label({
        text: '⚠',
        style_class: 'g-stats-widget g-stats-warning',
        y_align: Clutter.ActorAlign.CENTER,
      });
      this.add_child(this.warning);
    } else if (!shown && this.warning) {
      this.warning.destroy();
      this.warning = null;
    }
  }
}

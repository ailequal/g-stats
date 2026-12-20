// The dropdown: one compact section per module, in a fixed order and the same for every
// configuration, a status line that only appears when there is something to report, and two
// actions. See docs/ui.md.
//
// `record()` runs on every sample (it only appends to the history buffers); `update()`
// touches actors and is only called while the dropdown is open.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import type { Config } from '../../generated/Config.ts';
import type { Sample } from '../../generated/Sample.ts';
import type { TemperatureUnit } from '../../generated/TemperatureUnit.ts';
import {
  formatBytes,
  formatDuration,
  formatFrequency,
  formatHistoryWindow,
  formatLoad,
  formatPercent,
  formatPressure,
  formatRate,
  formatRpm,
  formatShare,
  formatSignal,
  formatTemperature,
} from '../../util/format.ts';
import {
  type BatteryInfo,
  cyclesText,
  healthText,
  powerText,
  timeText,
} from '../../util/battery.ts';
import { HISTORY_LENGTH, History, niceScale } from '../history.ts';
import { HistoryChart } from './chart.ts';
import { CachedLabel, DIM_OPACITY, InfoRow, ProcessTable, SectionHeader, UNKNOWN } from './rows.ts';
import { gtypeName } from '../../util/gtype.ts';

// The dropdown is the same for every configuration (only the top bar is configurable):
// every section, in a fixed order, with the same rows (docs/decisions.md).

/** Rows per top-process table: the daemon's `TOP_PROCESSES` (crates/daemon/src/sampler.rs). */
const TOP_PROCESSES = 4;

/** Value of a row that does not apply here, such as Swap on a machine without swap. */
const NONE = 'None';

export interface DropdownActions {
  /** Opens GNOME System Monitor; `null` hides the button (not installed). */
  openSystemMonitor: (() => void) | null;
  /** Opens config.toml in the default editor, creating it first if needed. */
  editConfig: () => void;
}

/** A dropdown section holding `children`, top to bottom. */
function section(children: readonly Clutter.Actor[]): St.BoxLayout {
  const box = new St.BoxLayout({
    style_class: 'g-stats-section',
    orientation: Clutter.Orientation.VERTICAL,
  });
  for (const child of children) {
    box.add_child(child);
  }
  return box;
}

function caption(): CachedLabel {
  return new CachedLabel({
    text: '',
    style_class: 'g-stats-chart-caption',
    x_align: Clutter.ActorAlign.END,
    opacity: DIM_OPACITY,
  });
}

export class DropdownView extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('DropdownView') }, this);
  }

  private readonly status = new CachedLabel({ text: '', style_class: 'g-stats-status' });
  private unit: TemperatureUnit = 'celsius';
  /** What the charts span: `HISTORY_LENGTH` samples at the interval in effect. */
  private historyWindow = formatHistoryWindow(HISTORY_LENGTH);

  // History for the charts, recorded on every sample.
  private readonly cpuHistory = new History();
  private readonly uploadHistory = new History();
  private readonly downloadHistory = new History();

  // Network
  private readonly netHeader = new SectionHeader('Network');
  /** Both rates in one row, like "Sent / received", to keep the dropdown short. */
  private readonly rates = new InfoRow('Upload / download');
  private readonly netChart = new HistoryChart();
  private readonly netCaption = caption();
  private readonly ipv4 = new InfoRow('IPv4 address');
  private readonly ipv6 = new InfoRow('IPv6 address');
  private readonly signal = new InfoRow('Wi-Fi signal');
  private readonly totals = new InfoRow('Sent / received');

  // Memory
  private readonly memHeader = new SectionHeader('Memory');
  private readonly memUsed = new InfoRow('Used');
  private readonly swap = new InfoRow('Swap');
  private readonly pressure = new InfoRow('Pressure');
  private readonly memTable = new ProcessTable('Top processes', TOP_PROCESSES);

  // CPU
  private readonly cpuHeader = new SectionHeader('CPU');
  private readonly cpuSplit = new InfoRow('User / system / I/O wait');
  private readonly cpuChart = new HistoryChart();
  private readonly cpuCaption = caption();
  private readonly frequency = new InfoRow('Frequency');
  private readonly load = new InfoRow('Load average');
  private readonly uptime = new InfoRow('Uptime');
  private readonly cpuTable = new ProcessTable('Top processes', TOP_PROCESSES);

  // Sensors: rows are created to match the machine's sensor list.
  private readonly sensorsHeader = new SectionHeader('Sensors');
  private readonly sensorRows = new St.BoxLayout({ orientation: Clutter.Orientation.VERTICAL });
  private readonly noSensors = new InfoRow('No supported sensors');
  private sensorLabels: string | null = null;

  // Battery: from UPower (battery-watcher.ts), shown only on machines with a battery.
  private readonly batteryHeader = new SectionHeader('Battery');
  private readonly batteryPower = new InfoRow('Power');
  private readonly batteryTime = new InfoRow('Time');
  private readonly batteryHealth = new InfoRow('Health');
  private readonly batteryCycles = new InfoRow('Charge cycles');
  private readonly batterySection = section([
    this.batteryHeader,
    this.batteryPower,
    this.batteryTime,
    this.batteryHealth,
    this.batteryCycles,
  ]);

  /**
   * Status line and sections, in a scroll view. GNOME caps a top bar menu at the screen
   * height (`max-height`, panelMenu.js), which only helps if part of the menu can scroll: with
   * long process tables the dropdown would otherwise run off the screen, footer included.
   * The footer stays outside, always visible. The scrollbar is an overlay, so it takes no
   * room when the dropdown fits.
   */
  private readonly body = new St.BoxLayout({
    style_class: 'g-stats-dropdown-content',
    orientation: Clutter.Orientation.VERTICAL,
  });

  constructor(actions: DropdownActions) {
    super({ style_class: 'g-stats-dropdown', orientation: Clutter.Orientation.VERTICAL });
    this.add_child(
      new St.ScrollView({
        style_class: 'g-stats-dropdown-scroll',
        hscrollbar_policy: St.PolicyType.NEVER,
        vscrollbar_policy: St.PolicyType.AUTOMATIC,
        overlay_scrollbars: true,
        y_expand: true,
        child: this.body,
      }),
    );

    this.status.visible = false;
    // Messages can be long (a config error names the key and the valid ones): wrap them at
    // the dropdown's width (max-width in the stylesheet) instead of widening the menu.
    this.status.clutter_text.line_wrap = true;
    this.status.clutter_text.ellipsize = Pango.EllipsizeMode.NONE;
    this.body.add_child(this.status);

    this.netChart.showDual(this.uploadHistory, this.downloadHistory, () =>
      niceScale(Math.max(this.uploadHistory.max(), this.downloadHistory.max())),
    );
    this.cpuChart.showSingle(this.cpuHistory);

    // The sections, in their fixed order: what is using the CPU and the memory first (their
    // process tables end up next to each other), then the network, the sensors, and the
    // battery on laptops.
    this.noSensors.setValue(UNKNOWN);
    this.noSensors.visible = false;
    this.batterySection.visible = false;
    for (const s of [
      section([
        this.cpuHeader,
        this.cpuSplit,
        this.cpuChart,
        this.cpuCaption,
        this.frequency,
        this.load,
        this.uptime,
        this.cpuTable,
      ]),
      section([this.memHeader, this.memUsed, this.swap, this.pressure, this.memTable]),
      section([
        this.netHeader,
        this.rates,
        this.netChart,
        this.netCaption,
        this.ipv4,
        this.ipv6,
        this.signal,
        this.totals,
      ]),
      section([this.sensorsHeader, this.sensorRows, this.noSensors]),
      this.batterySection,
    ]) {
      this.body.add_child(s);
    }

    this.add_child(this.buildFooter(actions));
  }

  private buildFooter(actions: DropdownActions): St.BoxLayout {
    const footer = new St.BoxLayout({ style_class: 'g-stats-footer' });
    const button = (label: string, onClick: () => void) => {
      const b = new St.Button({
        label,
        style_class: 'button g-stats-button',
        can_focus: true,
        x_expand: true,
      });
      b.connect('clicked', onClick);
      footer.add_child(b);
    };
    if (actions.openSystemMonitor) {
      button('System Monitor', actions.openSystemMonitor);
    }
    button('Edit Configuration', actions.editConfig);
    return footer;
  }

  /**
   * The refresh interval in effect (the daemon's `interval` message): the configured one, or
   * the power saver one. The charts span `HISTORY_LENGTH` samples at that interval.
   */
  setInterval(intervalMs: number): void {
    this.historyWindow = formatHistoryWindow((HISTORY_LENGTH * intervalMs) / 1000);
    this.cpuCaption.setText(this.historyWindow);
  }

  /** The only setting the dropdown follows: the temperature unit, shared with the top bar. */
  applyConfig(config: Config): void {
    this.unit = config.sensors.unit;
  }

  /** A problem worth showing at the top, or `null` to hide the line. */
  setStatus(text: string | null): void {
    this.status.visible = text !== null;
    if (text !== null) this.status.setText(text);
  }

  /** Appends a sample to the chart histories. Cheap; call for every sample. */
  record(sample: Sample): void {
    this.cpuHistory.push(sample.cpu ? sample.cpu.usage : null);
    this.uploadHistory.push(sample.network ? sample.network.tx_rate : null);
    this.downloadHistory.push(sample.network ? sample.network.rx_rate : null);
  }

  /** Refreshes the visible content. Call only while the dropdown is open. */
  update(sample: Sample): void {
    const detail = sample.detail;

    // Network
    const net = sample.network;
    this.netHeader.value.setText(net ? (net.interface ?? 'Offline') : '');
    this.rates.setValue(net ? `${formatRate(net.tx_rate)} / ${formatRate(net.rx_rate)}` : UNKNOWN);
    const scale = niceScale(Math.max(this.uploadHistory.max(), this.downloadHistory.max()));
    this.netCaption.setText(`${this.historyWindow} · up to ${formatRate(scale)}`);
    this.netChart.queue_repaint();
    const nd = detail?.network;
    this.ipv4.setValue(nd ? (nd.ipv4 ?? UNKNOWN) : UNKNOWN);
    // Rows that do not apply (no global IPv6, not on Wi-Fi) stay, so the layout never jumps.
    this.ipv6.setValue(nd ? (nd.ipv6 ?? NONE) : UNKNOWN);
    this.signal.setValue(nd && nd.signal_dbm !== null ? formatSignal(nd.signal_dbm) : UNKNOWN);
    this.totals.setValue(
      nd && nd.tx_total !== null && nd.rx_total !== null
        ? `${formatBytes(nd.tx_total)} / ${formatBytes(nd.rx_total)}`
        : UNKNOWN,
    );

    // Memory
    const mem = sample.memory;
    this.memHeader.value.setText(mem && mem.total > 0 ? formatPercent(mem.used / mem.total) : '');
    this.memUsed.setValue(mem ? `${formatBytes(mem.used)} of ${formatBytes(mem.total)}` : UNKNOWN);
    this.swap.setValue(
      !mem
        ? UNKNOWN
        : mem.swap_total > 0
          ? `${formatBytes(mem.swap_used)} of ${formatBytes(mem.swap_total)}`
          : NONE,
    );
    const pressure = detail?.memory.pressure ?? null;
    this.pressure.setValue(pressure === null ? UNKNOWN : formatPressure(pressure));

    // CPU
    const cpu = sample.cpu;
    this.cpuHeader.value.setText(cpu ? formatPercent(cpu.usage) : '');
    this.cpuSplit.setValue(
      cpu
        ? `${formatPercent(cpu.user)} / ${formatPercent(cpu.system)} / ${formatPercent(cpu.iowait)}`
        : UNKNOWN,
    );
    this.cpuChart.queue_repaint();
    const cd = detail?.cpu;
    const mhz = cd?.frequency_mhz ?? null;
    const uptime = cd?.uptime_s ?? null;
    this.frequency.setValue(mhz !== null ? formatFrequency(mhz) : UNKNOWN);
    this.load.setValue(cd?.load ? formatLoad(cd.load) : UNKNOWN);
    this.uptime.setValue(uptime !== null ? formatDuration(uptime) : UNKNOWN);

    // Top processes (null until the first scan).
    const processes = detail?.processes;
    if (processes) {
      this.cpuTable.update(processes.by_cpu, (p) => formatShare(p.cpu));
      this.memTable.update(processes.by_memory, (p) => formatBytes(p.memory));
    }

    // Sensors
    if (detail) {
      this.updateSensors(detail.sensors);
    }
  }

  /** Battery figures from UPower; `null` hides the section (no battery). */
  updateBattery(info: BatteryInfo | null): void {
    this.batterySection.visible = info !== null;
    if (!info) return;
    this.batteryHeader.value.setText(formatPercent(info.level));
    this.batteryPower.setValue(powerText(info));
    this.batteryTime.setValue(timeText(info));
    this.batteryHealth.setValue(healthText(info) ?? UNKNOWN);
    this.batteryCycles.setValue(cyclesText(info) ?? UNKNOWN);
  }

  private updateSensors(readings: NonNullable<Sample['detail']>['sensors']): void {
    const labels = readings.map((r) => r.label).join('\n');
    if (labels !== this.sensorLabels) {
      this.sensorLabels = labels;
      this.sensorRows.destroy_all_children();
      for (const reading of readings) {
        this.sensorRows.add_child(new InfoRow(reading.label));
      }
      // A machine without supported sensors (a virtual machine) still gets the section.
      this.noSensors.visible = readings.length === 0;
    }
    const rows = this.sensorRows.get_children() as InfoRow[];
    readings.forEach((reading, i) => {
      rows[i]?.setValue(
        reading.kind === 'fan'
          ? formatRpm(reading.value)
          : formatTemperature(reading.value, this.unit, true),
      );
    });
  }
}

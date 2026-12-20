// Battery figures from UPower, and how they are shown. No `gi://` imports: unit-tested under
// Node. The D-Bus side is in ../battery-watcher.ts.
//
// UPower (the service behind GNOME's battery icon) already polls the battery and publishes
// the result, so g-stats reads it there instead of from /sys/class/power_supply: on the
// reference ThinkPad a fresh sysfs read costs ~2.5 ms of CPU (an ACPI call into the embedded
// controller), while UPower's values cost nothing extra. See docs/data-sources.md.

import { formatDuration } from './format.ts';

/** UPower device types and states (UpDeviceKind, UpDeviceState). */
export const UP_TYPE_BATTERY = 2;
const UP_STATE_CHARGING = 1;
const UP_STATE_DISCHARGING = 2;
const UP_STATE_EMPTY = 3;
const UP_STATE_FULLY_CHARGED = 4;
const UP_STATE_PENDING_CHARGE = 5;
const UP_STATE_PENDING_DISCHARGE = 6;

/** The properties read from UPower's DisplayDevice: all system batteries combined. */
export interface DisplayDevice {
  isPresent: boolean;
  type: number;
  state: number;
  /** Percent, 0–100. */
  percentage: number;
  /** Watts, into the battery while charging, out of it while discharging. */
  energyRate: number;
  /** Seconds; 0 when UPower has no estimate. */
  timeToEmpty: number;
  timeToFull: number;
}

/** The properties read from each system battery (for health and cycles). */
export interface BatteryDevice {
  /** Watt-hours the battery holds when full now, and when new. */
  energyFull: number;
  energyFullDesign: number;
  /** Charge cycles; 0 or less when unknown. */
  chargeCycles: number;
}

export type PowerState = 'discharging' | 'charging' | 'plugged' | 'full' | 'unknown';

export interface BatteryInfo {
  state: PowerState;
  /** 0–1. */
  level: number;
  /** Watts while charging or discharging; `null` otherwise. */
  watts: number | null;
  /** Seconds until empty (discharging) or full (charging); `null` when unknown. */
  secondsLeft: number | null;
  /** Watt-hours of all system batteries when full now and when new; `null` when unknown. */
  energyFull: number | null;
  energyFullDesign: number | null;
  /** Known charge cycles, one per battery. */
  cycles: number[];
}

function powerState(state: number): PowerState {
  switch (state) {
    case UP_STATE_DISCHARGING:
    case UP_STATE_EMPTY:
    case UP_STATE_PENDING_DISCHARGE:
      return 'discharging';
    case UP_STATE_CHARGING:
      return 'charging';
    case UP_STATE_PENDING_CHARGE:
      return 'plugged';
    case UP_STATE_FULLY_CHARGED:
      return 'full';
    default:
      return 'unknown';
  }
}

/** Combines UPower's values; `null` when the machine has no battery (a desktop). */
export function batteryInfo(
  display: DisplayDevice,
  batteries: readonly BatteryDevice[],
): BatteryInfo | null {
  if (!display.isPresent || display.type !== UP_TYPE_BATTERY) {
    return null;
  }
  const state = powerState(display.state);
  const moving = state === 'discharging' || state === 'charging';
  const seconds =
    state === 'discharging' ? display.timeToEmpty : state === 'charging' ? display.timeToFull : 0;
  const full = batteries.reduce((sum, b) => sum + b.energyFull, 0);
  const design = batteries.reduce((sum, b) => sum + b.energyFullDesign, 0);
  const known = full > 0 && design > 0;
  return {
    state,
    level: Math.min(Math.max(display.percentage / 100, 0), 1),
    watts: moving && display.energyRate > 0 ? display.energyRate : null,
    secondsLeft: seconds > 0 ? seconds : null,
    energyFull: known ? full : null,
    energyFullDesign: known ? design : null,
    cycles: batteries.map((b) => b.chargeCycles).filter((c) => c > 0),
  };
}

/** `8.3 W`, `10.7 W`, `112 W`. */
export function formatWatts(watts: number): string {
  return watts < 99.95 ? `${watts.toFixed(1)} W` : `${Math.round(watts)} W`;
}

/**
 * The top bar widget: the draw while on battery (`10.7 W`), the charging power with a plus
 * (`+25.0 W`), `AC` when plugged in and idle. `null` hides the widget (no battery).
 */
export function widgetText(info: BatteryInfo | null): string | null {
  if (!info) return null;
  switch (info.state) {
    case 'discharging':
      return info.watts !== null ? formatWatts(info.watts) : '– W';
    case 'charging':
      return info.watts !== null ? `+${formatWatts(info.watts)}` : 'AC';
    case 'plugged':
    case 'full':
      return 'AC';
    case 'unknown':
      return '– W';
  }
}

/** The dropdown's "Power" row. */
export function powerText(info: BatteryInfo): string {
  switch (info.state) {
    case 'discharging':
      return info.watts !== null ? `${formatWatts(info.watts)} from battery` : 'On battery';
    case 'charging':
      return info.watts !== null ? `Charging at ${formatWatts(info.watts)}` : 'Charging';
    case 'plugged':
      return 'Plugged in, not charging';
    case 'full':
      return 'Plugged in, fully charged';
    case 'unknown':
      return '–';
  }
}

/**
 * The "Time" row, UPower's estimate: `2 h 36 min left` on battery, `1 h 5 min until full`
 * while charging, `–` otherwise (plugged in and idle, or no estimate yet). One row for both,
 * so the dropdown keeps its layout when the charger is plugged in or out.
 */
export function timeText(info: BatteryInfo): string {
  if (info.secondsLeft === null) return '–';
  switch (info.state) {
    case 'discharging':
      return `${formatDuration(info.secondsLeft)} left`;
    case 'charging':
      return `${formatDuration(info.secondsLeft)} until full`;
    default:
      return '–';
  }
}

/** `80% · 45.7 of 57.0 Wh`: capacity left compared with new. `null` when unknown. */
export function healthText(info: BatteryInfo): string | null {
  if (info.energyFull === null || info.energyFullDesign === null) return null;
  // New batteries can slightly exceed their design capacity: shown as 100 %.
  const health = Math.min(info.energyFull / info.energyFullDesign, 1);
  return `${Math.round(health * 100)}% · ${info.energyFull.toFixed(1)} of ${info.energyFullDesign.toFixed(1)} Wh`;
}

/** `313`, or `313 · 120` with two batteries; `null` when unknown. */
export function cyclesText(info: BatteryInfo): string | null {
  return info.cycles.length > 0 ? info.cycles.join(' · ') : null;
}

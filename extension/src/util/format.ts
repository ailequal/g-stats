// Human-readable formatting for the top bar and the dropdown.
//
// Byte quantities use decimal (SI) units, like GNOME's own apps: 1 KB = 1000 B.
// These functions are pure and run under Node for tests (see format.test.ts), so they must
// not import any `gi://` module.

const KB = 1000;
const MB = KB * 1000;
const GB = MB * 1000;
const TB = GB * 1000;

/**
 * Formats a transfer rate in bytes per second, e.g. `0 KB/s`, `340 KB/s`, `1.2 MB/s`.
 *
 * Rates under 1 MB/s are shown in whole KB/s (like Stats) so the text width stays stable;
 * from 1 MB/s one decimal is kept below 10 units.
 */
export function formatRate(bytesPerSecond: number): string {
  const value = Number.isFinite(bytesPerSecond) && bytesPerSecond > 0 ? bytesPerSecond : 0;
  if (value < MB) {
    return `${Math.round(value / KB)} KB/s`;
  }
  return `${scaled(value)}/s`;
}

/** Formats a size in bytes, e.g. `512 MB`, `7.4 GB`, `16 GB`. */
export function formatBytes(bytes: number): string {
  const value = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  if (value < KB) {
    return `${Math.round(value)} B`;
  }
  if (value < MB) {
    return `${Math.round(value / KB)} KB`;
  }
  return scaled(value);
}

function scaled(value: number): string {
  const [divisor, unit] =
    value >= TB ? [TB, 'TB'] : value >= GB ? [GB, 'GB'] : value >= MB ? [MB, 'MB'] : [KB, 'KB'];
  const amount = value / divisor;
  // One decimal below 10 (1.2 GB), none above (12 GB). Round first so 9.96 becomes "10".
  const rounded = Math.round(amount * 10) / 10;
  return rounded < 10 ? `${rounded.toFixed(1)} ${unit}` : `${Math.round(amount)} ${unit}`;
}

/** Formats a fraction in `0..1` as a whole percentage, e.g. `0.476` → `48%`. */
export function formatPercent(fraction: number): string {
  const value = Number.isFinite(fraction) ? Math.min(Math.max(fraction, 0), 1) : 0;
  return `${Math.round(value * 100)}%`;
}

/**
 * Formats a temperature given in °C: `40°` for the compact top bar, or `40 °C` / `104 °F`
 * with `withUnit` (the dropdown, where the unit should be explicit).
 */
export function formatTemperature(
  celsius: number,
  unit: 'celsius' | 'fahrenheit',
  withUnit = false,
): string {
  const suffix = withUnit ? (unit === 'fahrenheit' ? ' °F' : ' °C') : '°';
  if (!Number.isFinite(celsius)) {
    return `–${suffix}`;
  }
  const value = unit === 'fahrenheit' ? (celsius * 9) / 5 + 32 : celsius;
  return `${Math.round(value)}${suffix}`;
}

/** Formats a frequency in MHz as GHz with one decimal, e.g. `899` → `0.9 GHz`. */
export function formatFrequency(mhz: number): string {
  return `${(mhz / 1000).toFixed(1)} GHz`;
}

/** Formats the three load averages, e.g. `4.47  2.81  3.87`. */
export function formatLoad(load: readonly [number, number, number]): string {
  return load.map((v) => v.toFixed(2)).join('  ');
}

/**
 * Formats an uptime in seconds with its two largest units: `45 s`, `12 min`, `9 h 17 min`,
 * `3 d 4 h`.
 */
export function formatDuration(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const days = Math.floor(s / 86_400);
  const hours = Math.floor((s % 86_400) / 3_600);
  const minutes = Math.floor((s % 3_600) / 60);
  if (days > 0) return hours > 0 ? `${days} d ${hours} h` : `${days} d`;
  if (hours > 0) return minutes > 0 ? `${hours} h ${minutes} min` : `${hours} h`;
  if (minutes > 0) return `${minutes} min`;
  return `${s} s`;
}

/**
 * Describes a Wi-Fi signal level, e.g. `-50 dBm · Excellent`. Thresholds follow the usual
 * rules of thumb: −50 dBm or better is excellent, −60 good, −70 fair, below that weak.
 */
export function formatSignal(dbm: number): string {
  const quality = dbm >= -50 ? 'Excellent' : dbm >= -60 ? 'Good' : dbm >= -70 ? 'Fair' : 'Weak';
  return `${dbm} dBm · ${quality}`;
}

/**
 * Describes the time span a history chart covers: `Last 30 s`, `Last minute`,
 * `Last 2 minutes`.
 */
export function formatHistoryWindow(seconds: number): string {
  const s = Math.round(seconds);
  if (s < 60) return `Last ${s} s`;
  if (s === 60) return 'Last minute';
  const minutes = Math.round(s / 60);
  return minutes === 1 ? 'Last minute' : `Last ${minutes} minutes`;
}

/** Formats a fan speed, e.g. `4084 RPM`. */
export function formatRpm(rpm: number): string {
  return `${Math.round(rpm)} RPM`;
}

/** Like `formatPercent`, with one decimal below 10 % (`2.5%`), for process shares. */
export function formatShare(fraction: number): string {
  const value = Number.isFinite(fraction) ? Math.min(Math.max(fraction, 0), 1) * 100 : 0;
  return value < 10 ? `${value.toFixed(1)}%` : `${Math.round(value)}%`;
}

/**
 * Describes memory pressure (PSI `some avg10`, percent of time stalled): `Normal` below 1 %,
 * `Moderate · 4%` below 10 %, `High · 23%` above.
 */
export function formatPressure(percent: number): string {
  if (percent < 1) return 'Normal';
  const label = percent < 10 ? 'Moderate' : 'High';
  return `${label} · ${Math.round(percent)}%`;
}

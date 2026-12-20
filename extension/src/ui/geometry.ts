// Pure layout math for the top bar charts. No `gi://` imports: unit-tested under Node.

/**
 * Width in logical pixels of the bar chart frame for a number of bars.
 *
 * Same steps as Stats' bar chart widget, so the proportions match the macOS reference:
 * 1 bar → 10 px, 2 → 22, up to 4 → 30, up to 8 → 40, up to 12 → 50, up to 16 → 76,
 * up to 32 → 84, more → 118.
 */
export function barChartWidth(bars: number): number {
  if (bars <= 1) return 10;
  if (bars === 2) return 22;
  if (bars <= 4) return 30;
  if (bars <= 8) return 40;
  if (bars <= 12) return 50;
  if (bars <= 16) return 76;
  if (bars <= 32) return 84;
  return 118;
}

/** Gap between two bars, in device pixels. */
export const BAR_GAP_PX = 1;

/** Frame line width in logical pixels (see `.g-stats-chart` in stylesheet.css). */
export const BAR_FRAME_BORDER = 1;

/**
 * Space from the frame's outer edge to the bars, in logical pixels: the border plus one
 * device pixel of air.
 */
export function barFrameInset(scale: number): number {
  return BAR_FRAME_BORDER + 1 / scale;
}

/** How `count` equal bars fill a width: each `bar` device pixels wide, `gap` apart, `total` in all. */
export interface BarColumns {
  bar: number;
  gap: number;
  total: number;
}

/**
 * Equal bars for about `widthPx` device pixels: every bar gets the same whole number of
 * pixels, so none looks thicker than its neighbours. `total` is the width that holds them
 * exactly, the closest to `widthPx` (it may be a few pixels more or less). The gaps are
 * dropped when they would leave less than a pixel per bar.
 */
export function barColumns(count: number, widthPx: number, gapPx = BAR_GAP_PX): BarColumns {
  if (count <= 0 || widthPx <= 0) {
    return { bar: 0, gap: 0, total: 0 };
  }
  const gap = widthPx - gapPx * (count - 1) >= count ? gapPx : 0;
  const bar = Math.max(1, Math.round((widthPx - gap * (count - 1)) / count));
  return { bar, gap, total: bar * count + gap * (count - 1) };
}

/**
 * Logical width of the bar chart frame for `count` bars at a display `scale`: the Stats step
 * (`barChartWidth`), adjusted by a few pixels so that equal bars fill the inside exactly.
 */
export function barFrameWidth(count: number, scale: number): number {
  if (count <= 0) {
    return barChartWidth(count);
  }
  const inset = barFrameInset(scale);
  const nominal = Math.round((barChartWidth(count) - 2 * inset) * scale);
  return barColumns(count, nominal).total / scale + 2 * inset;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Rectangles for bars inside a frame of `width` × `height` (logical pixels), growing from
 * the bottom. Values are fractions, clamped to `0..1`.
 *
 * Every bar has the same width (`barColumns`) and every edge falls on a whole device pixel
 * (`scale` = device pixels per logical pixel), so the bars stay crisp and even instead of
 * being blurred by anti-aliasing or alternating between two widths. A frame sized with
 * `barFrameWidth` is filled exactly; in any other width the bars are centered.
 */
export function barRects(
  values: readonly number[],
  width: number,
  height: number,
  scale = 1,
  gapPx = BAR_GAP_PX,
): Rect[] {
  const count = values.length;
  const deviceWidth = Math.round(width * scale);
  const deviceHeight = Math.round(height * scale);
  if (count === 0 || deviceWidth <= 0 || deviceHeight <= 0) {
    return [];
  }
  const { bar, gap, total } = barColumns(count, deviceWidth, gapPx);
  const offset = Math.max(0, Math.floor((deviceWidth - total) / 2));
  return values.map((value, i) => {
    const fraction = Number.isFinite(value) ? Math.min(Math.max(value, 0), 1) : 0;
    const left = offset + i * (bar + gap);
    const top = deviceHeight - Math.round(deviceHeight * fraction);
    return {
      x: left / scale,
      y: top / scale,
      width: bar / scale,
      height: (deviceHeight - top) / scale,
    };
  });
}

/**
 * Quantizes values to whole device pixels of bar height, so a repaint can be skipped when
 * nothing visible changed. Returns a string key for cheap comparison.
 */
export function barsKey(values: readonly number[], height: number): string {
  return values
    .map((v) => Math.round((Number.isFinite(v) ? Math.min(Math.max(v, 0), 1) : 0) * height))
    .join(',');
}

/**
 * Activity threshold for the network dots, in bytes per second. Like Stats, a dot is
 * dimmed while its direction moves at least 1 KiB/s.
 */
export const ACTIVITY_THRESHOLD = 1024;

/** Dot opacity ("stats" style): full when idle, dimmed when active (Stats' monochrome greys on black). */
export function dotOpacity(direction: 'upload' | 'download', bytesPerSecond: number): number {
  if (!(bytesPerSecond >= ACTIVITY_THRESHOLD)) {
    return 1;
  }
  return direction === 'upload' ? 145 / 255 : 113 / 255;
}

/** Arrow opacity while its direction is idle ("gnome" style). */
export const ARROW_IDLE_OPACITY = 0.4;

/** Arrow opacity ("gnome" style): lit while traffic flows in its direction, dim when idle. */
export function arrowOpacity(bytesPerSecond: number): number {
  return bytesPerSecond >= ACTIVITY_THRESHOLD ? 1 : ARROW_IDLE_OPACITY;
}

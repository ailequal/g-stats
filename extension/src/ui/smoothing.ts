// Light smoothing for the top bar's CPU bars (`cpu.smoothing`). No `gi://` imports:
// unit-tested under Node.
//
// Raw per-core usage jumps around by a few percent every second, so with a 12–18 px bar
// nearly every tick moves some bar by a pixel: visible jitter, and a redraw each time.
// Two steps calm it down, chosen by replaying a recorded trace of this machine (see
// docs/ui.md for the numbers):
//
// 1. Fast rise, slow fall: each bar moves towards the new value by a fraction of the gap,
//    a large one when the value rises (a spike shows within a tick) and a smaller one when
//    it falls (bars settle instead of flickering). The fractions derive from time
//    constants, so the bars behave the same at 1 s and at 2 s (power saver).
// 2. Pixel hysteresis: a bar keeps its pixel height until the smoothed value is clearly past
//    the next pixel boundary, so values hovering on a boundary do not toggle a pixel back
//    and forth.

/** Time constant while a bar rises: 70 % of the gap closed after 1 s. */
export const RISE_TAU_S = -1 / Math.log(1 - 0.7);
/** Time constant while a bar falls: 50 % of the gap closed after 1 s. */
export const FALL_TAU_S = -1 / Math.log(1 - 0.5);
/** How far past the rounding boundary (in device pixels) a value must go to move a bar. */
export const HOLD_MARGIN_PX = 0.25;

/** Seconds between samples are clamped to this range (first sample, stalls). */
const MIN_DT_S = 0.05;
const MAX_DT_S = 10;

const clamp01 = (v: number) => (Number.isFinite(v) ? Math.min(Math.max(v, 0), 1) : 0);

/** Exponential smoothing with separate rise and fall time constants. */
export class BarSmoother {
  private shown: number[] | null = null;

  /**
   * Smooths one sample of values (fractions in `0..1`) taken `dtS` seconds after the
   * previous one. The first sample, or one with a different number of bars, is shown as is.
   */
  step(values: readonly number[], dtS: number): number[] {
    const prev = this.shown;
    if (!prev || prev.length !== values.length) {
      this.shown = values.map(clamp01);
      return [...this.shown];
    }
    const dt = Math.min(Math.max(dtS, MIN_DT_S), MAX_DT_S);
    const rise = 1 - Math.exp(-dt / RISE_TAU_S);
    const fall = 1 - Math.exp(-dt / FALL_TAU_S);
    this.shown = prev.map((old, i) => {
      const target = clamp01(values[i] ?? 0);
      return old + (target > old ? rise : fall) * (target - old);
    });
    return [...this.shown];
  }

  reset(): void {
    this.shown = null;
  }
}

/**
 * Pixel heights with hysteresis: for each bar, `exactPx` (value × bar height in device
 * pixels) rounded to whole pixels, except that a bar keeps its `held` height while the
 * exact height stays within `0.5 + margin` px of it. Without `held` (first layout, other
 * bar count) this is plain rounding.
 */
export function holdPixels(
  exactPx: readonly number[],
  held: readonly number[] | null,
  margin = HOLD_MARGIN_PX,
): number[] {
  return exactPx.map((exact, i) => {
    const prev = held && held.length === exactPx.length ? held[i] : undefined;
    if (prev !== undefined && Math.abs(exact - prev) <= 0.5 + margin) {
      return prev;
    }
    return Math.round(exact);
  });
}

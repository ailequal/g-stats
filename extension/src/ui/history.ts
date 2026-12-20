// Fixed-size history of recent values for the dropdown charts. Pure: unit-tested under Node.

/** Number of samples kept: one minute at the default 1 s interval. */
export const HISTORY_LENGTH = 60;

/** A ring buffer of numbers, oldest first when read. Missing samples are `null`. */
export class History {
  readonly capacity: number;
  private readonly values: (number | null)[];
  private next = 0;
  private filled = 0;

  constructor(capacity = HISTORY_LENGTH) {
    this.capacity = capacity;
    this.values = Array.from({ length: capacity }, () => null);
  }

  push(value: number | null): void {
    this.values[this.next] = value;
    this.next = (this.next + 1) % this.capacity;
    this.filled = Math.min(this.filled + 1, this.capacity);
  }

  /** All slots, oldest first, padded with `null` at the start until full. */
  toArray(): (number | null)[] {
    return [...this.values.slice(this.next), ...this.values.slice(0, this.next)];
  }

  /** Largest value present, or 0. */
  max(): number {
    let max = 0;
    for (const v of this.values) {
      if (v !== null && v > max) max = v;
    }
    return max;
  }

  get length(): number {
    return this.filled;
  }

  clear(): void {
    this.values.fill(null);
    this.next = 0;
    this.filled = 0;
  }
}

/**
 * Rounds a rate up to a "nice" chart scale (1, 2 or 5 × 10^n), with a floor so an idle
 * network does not make noise look like a burst. Values in bytes per second.
 */
export function niceScale(value: number, floor = 10_000): number {
  const v = Math.max(value, floor);
  const magnitude = 10 ** Math.floor(Math.log10(v));
  for (const step of [1, 2, 5, 10]) {
    if (v <= step * magnitude) return step * magnitude;
  }
  return 10 * magnitude;
}

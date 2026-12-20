// History chart for the dropdown: the last minute of CPU usage (filled area) or network
// traffic (upload above the middle line, download below, like Stats). Drawn with Cairo, and
// only repainted while the dropdown is open.

import GObject from 'gi://GObject';
import St from 'gi://St';

import type { History } from '../history.ts';
import { gtypeName } from '../../util/gtype.ts';

type CairoContext = ReturnType<St.DrawingArea['get_context']>;

export class HistoryChart extends St.DrawingArea {
  static {
    GObject.registerClass({ GTypeName: gtypeName('HistoryChart') }, this);
  }

  private series: { above: History; below: History | null; scale: () => number } | null = null;

  constructor() {
    super({ style_class: 'g-stats-history-chart', x_expand: true });
    this.connect('repaint', () => this.draw());
    this.connect('style-changed', () => this.queue_repaint());
  }

  /** One series filling the chart from the bottom; values are fractions `0..1`. */
  showSingle(history: History): void {
    this.series = { above: history, below: null, scale: () => 1 };
  }

  /** Two series mirrored around the middle line, sharing a scale. */
  showDual(above: History, below: History, scale: () => number): void {
    this.series = { above, below, scale };
  }

  private draw(): void {
    const cr = this.get_context();
    try {
      const [width, height] = this.get_surface_size();
      const c = this.get_theme_node().get_foreground_color();
      const rgb = [c.red / 255, c.green / 255, c.blue / 255] as const;
      const lineWidth = 1 / this.get_resource_scale();

      // Baseline (or middle line for dual charts).
      const series = this.series;
      const middle = series?.below ? height / 2 : height - lineWidth / 2;
      cr.setSourceRGBA(...rgb, 0.25);
      cr.setLineWidth(lineWidth);
      cr.moveTo(0, middle);
      cr.lineTo(width, middle);
      cr.stroke();
      if (!series) return;

      const scale = series.scale();
      const span = series.below ? height / 2 : height;
      plot(cr, series.above.toArray(), width, middle, -span / scale, span, rgb, 1);
      if (series.below) {
        plot(cr, series.below.toArray(), width, middle, span / scale, span, rgb, 0.6);
      }
    } finally {
      cr.$dispose();
    }
  }
}

/**
 * Draws one series as bars, one per sample, growing from `base` by `pixelsPerUnit`
 * (negative grows upwards), clamped to `span` pixels. Missing samples stay empty.
 */
function plot(
  cr: CairoContext,
  values: readonly (number | null)[],
  width: number,
  base: number,
  pixelsPerUnit: number,
  span: number,
  rgb: readonly [number, number, number],
  opacity: number,
): void {
  const step = width / values.length;
  values.forEach((value, i) => {
    if (value === null || value <= 0) return;
    const length = Math.min(Math.abs(value * pixelsPerUnit), span);
    const y = pixelsPerUnit < 0 ? base - length : base;
    cr.rectangle(i * step, y, Math.max(step - 0.5, 0.5), length);
  });
  cr.setSourceRGBA(...rgb, 0.75 * opacity);
  cr.fill();
}

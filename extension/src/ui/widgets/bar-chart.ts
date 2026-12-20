// Bar chart widget: a label next to a rounded frame holding one bar per value, filled from
// the bottom, in monochrome. Used for memory (one bar) and CPU (one bar per core).
//
// Two looks (`panel.style`): "gnome" puts a symbolic icon before a frame as tall as the top
// bar's status icons; "stats" mirrors Stats' `bar_chart` widget, with tiny stacked letters
// ("C P U") and a frame almost as tall as the bar.
//
// Bars are plain actors moved and resized in place, not a Cairo drawing: re-rendering an
// St.DrawingArea re-uploads a texture synchronously (~0.3 ms per update measured in
// gnome-shell 50), while resizing a few small actors costs a fraction of that.
// See docs/performance.md.

import Clutter from 'gi://Clutter';
import type Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import GObject from 'gi://GObject';
import St from 'gi://St';

import type { PanelStyle } from '../../generated/PanelStyle.ts';
import { barChartWidth, barFrameInset, barFrameWidth, barRects, barsKey } from '../geometry.ts';
import { BarSmoother, holdPixels } from '../smoothing.ts';
import { foregroundCss } from '../theme.ts';
import { gtypeName } from '../../util/gtype.ts';

export class BarChartWidget extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('BarChartWidget') }, this);
  }

  private readonly frame: St.Widget;
  private bars: St.Widget[] = [];
  private values: number[] = [];
  private barStyle = '';
  private layoutKey = '';
  /** Set by `setSmoothing(true)`: smooths values and holds pixel heights (smoothing.ts). */
  private smoother: BarSmoother | null = null;
  private lastSampleUs = 0;
  /** Pixel heights shown, and the device height they were computed for (hysteresis). */
  private heldPx: number[] | null = null;
  private heldFor = 0;

  /**
   * @param letters label of the "stats" style, such as `CPU`; also the accessible name
   * @param icon label of the "gnome" style
   */
  constructor(style: PanelStyle, letters: string, icon: Gio.Icon) {
    super({ style_class: 'g-stats-widget g-stats-bar-chart', y_align: Clutter.ActorAlign.FILL });
    const gnome = style === 'gnome';

    this.add_child(
      gnome
        ? new St.Icon({
            gicon: icon,
            style_class: 'g-stats-icon',
            accessible_name: letters,
            y_align: Clutter.ActorAlign.CENTER,
          })
        : new St.Label({
            text: [...letters].join('\n'),
            style_class: 'g-stats-vertical-label',
            y_align: Clutter.ActorAlign.CENTER,
          }),
    );

    // No layout manager: bars are positioned explicitly inside the frame. "stats" stretches
    // it to the bar's height (minus the CSS margins); "gnome" gives it a fixed CSS height
    // and centers it.
    this.frame = new St.Widget({
      style_class: gnome ? 'g-stats-chart g-stats-chart-icon-size' : 'g-stats-chart',
      y_expand: !gnome,
      y_align: gnome ? Clutter.ActorAlign.CENTER : Clutter.ActorAlign.FILL,
      width: barChartWidth(1),
    });
    this.frame.connect('notify::height', () => this.layoutBars());
    // On a display with another scale, the frame is resized so equal bars still fill it.
    this.frame.connect('resource-scale-changed', () => {
      this.fitFrame();
      this.layoutBars();
    });
    this.add_child(this.frame);

    // Colors come from the theme: re-apply them whenever the style changes.
    this.connect('style-changed', () => this.applyColors());
  }

  /** Shows new values (fractions in `0..1`). Moves bars only if one changed by a pixel. */
  setValues(values: readonly number[]): void {
    const now = GLib.get_monotonic_time();
    this.values = this.smoother
      ? this.smoother.step(values, (now - this.lastSampleUs) / 1e6)
      : [...values];
    this.lastSampleUs = now;
    if (values.length !== this.bars.length) {
      this.rebuildBars(values.length);
    }
    this.layoutBars();
  }

  /** Turns light smoothing on or off (`cpu.smoothing`); takes effect with the next value. */
  setSmoothing(enabled: boolean): void {
    if (enabled === (this.smoother !== null)) {
      return;
    }
    this.smoother = enabled ? new BarSmoother() : null;
    this.heldPx = null;
  }

  private rebuildBars(count: number): void {
    for (const bar of this.bars) {
      bar.destroy();
    }
    this.bars = Array.from({ length: count }, () => {
      const bar = new St.Widget({ style_class: 'g-stats-chart-bar', style: this.barStyle });
      this.frame.add_child(bar);
      return bar;
    });
    this.fitFrame();
  }

  /** Sizes the frame so that equal bars fill it exactly (geometry.ts `barFrameWidth`). */
  private fitFrame(): void {
    this.frame.width = barFrameWidth(this.bars.length, this.frame.get_resource_scale());
    this.layoutKey = '';
  }

  private layoutBars(): void {
    const scale = this.frame.get_resource_scale();
    // Inside the border, with one device pixel of air around the bars.
    const inset = barFrameInset(scale);
    const width = this.frame.width - inset * 2;
    const height = this.frame.height - inset * 2;
    const values = this.smoother ? this.heldValues(Math.round(height * scale)) : this.values;
    const key = `${width}x${height}@${scale}:${barsKey(values, height * scale)}`;
    if (key === this.layoutKey || height <= 0) {
      return;
    }
    this.layoutKey = key;
    const rects = barRects(values, width, height, scale);
    rects.forEach((rect, i) => {
      const bar = this.bars[i];
      if (bar) {
        bar.set_position(inset + rect.x, inset + rect.y);
        bar.set_size(rect.width, rect.height);
      }
    });
  }

  /** The values snapped to the held pixel heights of a bar `deviceHeight` pixels tall. */
  private heldValues(deviceHeight: number): number[] {
    if (deviceHeight <= 0) {
      return this.values;
    }
    const exact = this.values.map((v) => Math.min(Math.max(v, 0), 1) * deviceHeight);
    // A new height (scale or theme change) starts over with plain rounding.
    this.heldPx = holdPixels(exact, this.heldFor === deviceHeight ? this.heldPx : null);
    this.heldFor = deviceHeight;
    return this.heldPx.map((px) => px / deviceHeight);
  }

  private applyColors(): void {
    this.frame.set_style(`border-color: ${foregroundCss(this)};`);
    this.barStyle = `background-color: ${foregroundCss(this)};`;
    for (const bar of this.bars) {
      bar.set_style(this.barStyle);
    }
  }
}

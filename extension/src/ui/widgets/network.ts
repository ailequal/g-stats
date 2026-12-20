// Network speed widget: two right-aligned rows, upload on top and download below, each with
// an activity marker on the left. Mirrors Stats' `speed` widget (two rows, monochrome).
//
// The marker depends on `panel.style`:
// - "gnome": an up or down arrow (a symbolic icon), lit while traffic flows in its
//   direction and dim when idle, so the direction is explicit.
// - "stats": a dot, as in Stats: full text color while idle, dimmed while traffic flows.
//
// Activity changes only the marker's opacity: no repaint, no relayout.

import Clutter from 'gi://Clutter';
import type Gio from 'gi://Gio';
import GObject from 'gi://GObject';
import St from 'gi://St';

import type { PanelStyle } from '../../generated/PanelStyle.ts';
import { formatRate } from '../../util/format.ts';
import { arrowOpacity, dotOpacity } from '../geometry.ts';
import { foregroundCss } from '../theme.ts';
import { gtypeName } from '../../util/gtype.ts';

const DOT_SIZE = 6;

type Direction = 'upload' | 'download';

/** Icons of the "gnome" style markers. */
export interface NetworkIcons {
  upload: Gio.Icon;
  download: Gio.Icon;
}

/** A round marker in the panel text color ("stats" style). */
class Dot extends St.Widget {
  static {
    GObject.registerClass({ GTypeName: gtypeName('NetworkDot') }, this);
  }

  constructor() {
    super({
      style_class: 'g-stats-dot',
      width: DOT_SIZE,
      height: DOT_SIZE,
      y_align: Clutter.ActorAlign.CENTER,
    });
    this.connect('style-changed', () =>
      this.set_style(`background-color: ${foregroundCss(this)}; border-radius: ${DOT_SIZE / 2}px;`),
    );
  }
}

class Row extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('NetworkRow') }, this);
  }

  private readonly marker: St.Widget;
  private readonly label = new St.Label({
    text: formatRate(0),
    style_class: 'g-stats-value g-stats-network-value',
    // The row has a fixed minimum width; the label takes the spare room and right-aligns.
    x_expand: true,
    x_align: Clutter.ActorAlign.END,
    y_align: Clutter.ActorAlign.CENTER,
  });
  private readonly opacityFor: (bytesPerSecond: number) => number;
  private shownText = formatRate(0);
  private shownOpacity = -1;

  constructor(direction: Direction, style: PanelStyle, icons: NetworkIcons) {
    super({ style_class: 'g-stats-network-row', y_expand: true });
    if (style === 'gnome') {
      this.marker = new St.Icon({
        gicon: icons[direction],
        style_class: 'g-stats-arrow',
        y_align: Clutter.ActorAlign.CENTER,
      });
      this.opacityFor = arrowOpacity;
    } else {
      this.marker = new Dot();
      this.opacityFor = (bytesPerSecond) => dotOpacity(direction, bytesPerSecond);
    }
    this.add_child(this.marker);
    this.add_child(this.label);
    this.setRate(0);
  }

  setRate(bytesPerSecond: number): void {
    // Compared in JS: reading `label.text` back would be a GObject call every tick.
    const text = formatRate(bytesPerSecond);
    if (text !== this.shownText) {
      this.shownText = text;
      this.label.text = text;
    }
    const opacity = Math.round(this.opacityFor(bytesPerSecond) * 255);
    if (opacity !== this.shownOpacity) {
      this.shownOpacity = opacity;
      this.marker.opacity = opacity;
    }
  }
}

export class NetworkWidget extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('NetworkWidget') }, this);
  }

  private readonly upload: Row;
  private readonly download: Row;

  constructor(style: PanelStyle, icons: NetworkIcons) {
    super({
      style_class: 'g-stats-widget g-stats-network',
      orientation: Clutter.Orientation.VERTICAL,
      y_align: Clutter.ActorAlign.CENTER,
    });
    this.upload = new Row('upload', style, icons);
    this.download = new Row('download', style, icons);
    this.add_child(this.upload);
    this.add_child(this.download);
  }

  /** Rates in bytes per second; `null` shows zero (no data yet, or offline). */
  setRates(upload: number | null, download: number | null): void {
    this.upload.setRate(upload ?? 0);
    this.download.setRate(download ?? 0);
  }
}

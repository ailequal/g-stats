// Temperature widget: one value such as `46°`, like Stats' sensors widget.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import type { TemperatureUnit } from '../../generated/TemperatureUnit.ts';
import { formatTemperature } from '../../util/format.ts';
import { gtypeName } from '../../util/gtype.ts';

export class TemperatureWidget extends St.Label {
  static {
    GObject.registerClass({ GTypeName: gtypeName('TemperatureWidget') }, this);
  }

  constructor() {
    super({
      text: formatTemperature(Number.NaN, 'celsius'),
      style_class: 'g-stats-widget g-stats-value g-stats-temperature',
      y_align: Clutter.ActorAlign.CENTER,
    });
  }

  /** Celsius in, displayed in `unit`; `null` shows a dash (no supported sensor). */
  private shownText = formatTemperature(Number.NaN, 'celsius');

  setTemperature(celsius: number | null, unit: TemperatureUnit): void {
    const text = formatTemperature(celsius ?? Number.NaN, unit);
    if (text !== this.shownText) {
      this.shownText = text;
      this.text = text;
    }
  }
}

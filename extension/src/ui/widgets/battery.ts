// Battery widget (optional, `"battery"` in `panel.widgets`): the power the laptop draws, such
// as `10.7 W`, the charging power (`+25.0 W`) or `AC`. GNOME's own battery icon already
// shows the level, so this widget shows what it does not. Hidden on machines without a
// battery. Data comes from UPower (see battery-watcher.ts), about every 30 s.
//
// Watts keep a fixed width (`.g-stats-battery-watts`), so a changing reading never shifts the
// top bar; `AC` takes only its own width, so no gap opens before it. The bar moves once, when
// the charger is plugged in or out.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import St from 'gi://St';

import { gtypeName } from '../../util/gtype.ts';

export class BatteryWidget extends St.Label {
  static {
    GObject.registerClass({ GTypeName: gtypeName('BatteryWidget') }, this);
  }

  private shownText: string | null = '';

  constructor() {
    super({
      text: '',
      style_class: 'g-stats-widget g-stats-value g-stats-battery',
      y_align: Clutter.ActorAlign.CENTER,
      visible: false,
    });
  }

  /** The text to show (util/battery.ts `widgetText`), or `null` to hide the widget. */
  setText(text: string | null): void {
    if (text === this.shownText) return;
    this.shownText = text;
    this.visible = text !== null;
    if (text === null) return;
    this.text = text;
    if (/\d/.test(text)) {
      this.add_style_class_name('g-stats-battery-watts');
    } else {
      this.remove_style_class_name('g-stats-battery-watts');
    }
  }
}

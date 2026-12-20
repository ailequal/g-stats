// Building blocks of the dropdown: section headers, label/value rows and process tables.
// Every setter compares with the text shown (kept in JS) and touches the actor only when it
// changed, like the top bar widgets.

import Clutter from 'gi://Clutter';
import GObject from 'gi://GObject';
import Pango from 'gi://Pango';
import St from 'gi://St';

import type { ProcessUsage } from '../../generated/ProcessUsage.ts';
import { gtypeName } from '../../util/gtype.ts';

/** Placeholder while a value is not known yet (first tick after opening). */
export const UNKNOWN = '–';

/**
 * Opacity of secondary text. Dimming through opacity instead of a CSS color keeps the
 * theme's own text color, so it works in light and dark menus.
 */
export const DIM_OPACITY = 150;

/** An `St.Label` that only updates its actor when the text changes. */
export class CachedLabel extends St.Label {
  static {
    GObject.registerClass({ GTypeName: gtypeName('CachedLabel') }, this);
  }

  private shown: string;

  constructor(params: Partial<St.Label.ConstructorProps> & { text?: string }) {
    super(params);
    this.shown = params.text ?? '';
  }

  setText(text: string): void {
    if (text !== this.shown) {
      this.shown = text;
      this.text = text;
    }
  }
}

/** A section title on the left with a headline value on the right. */
export class SectionHeader extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('SectionHeader') }, this);
  }

  readonly value: CachedLabel;

  constructor(title: string) {
    super({ style_class: 'g-stats-section-header' });
    this.add_child(
      new St.Label({ text: title, style_class: 'g-stats-section-title', x_expand: true }),
    );
    this.value = new CachedLabel({ text: '', style_class: 'g-stats-section-value g-stats-value' });
    this.add_child(this.value);
  }
}

/** A dim label on the left and a value on the right. */
export class InfoRow extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('InfoRow') }, this);
  }

  private readonly value: CachedLabel;
  private shownVisible = true;

  constructor(label: string) {
    super({ style_class: 'g-stats-row' });
    this.add_child(
      new St.Label({
        text: label,
        style_class: 'g-stats-row-label',
        x_expand: true,
        opacity: DIM_OPACITY,
      }),
    );
    this.value = new CachedLabel({
      text: UNKNOWN,
      style_class: 'g-stats-row-value g-stats-value',
      x_align: Clutter.ActorAlign.END,
    });
    this.add_child(this.value);
  }

  /** Shows `text`, or hides the row when it is `null`. */
  setValue(text: string | null): void {
    const visible = text !== null;
    if (visible !== this.shownVisible) {
      this.shownVisible = visible;
      this.visible = visible;
    }
    if (text !== null) {
      this.value.setText(text);
    }
  }
}

class ProcessRow extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('ProcessRow') }, this);
  }

  private readonly nameLabel = new CachedLabel({
    text: '',
    style_class: 'g-stats-process-name',
    x_expand: true,
  });
  private readonly count = new CachedLabel({
    text: '',
    style_class: 'g-stats-process-count',
    opacity: DIM_OPACITY,
  });
  private readonly value = new CachedLabel({
    text: '',
    style_class: 'g-stats-row-value g-stats-value',
  });

  constructor() {
    super({ style_class: 'g-stats-row g-stats-process-row' });
    this.nameLabel.clutter_text.ellipsize = Pango.EllipsizeMode.END;
    this.add_child(this.nameLabel);
    this.add_child(this.count);
    this.add_child(this.value);
  }

  setProcess(name: string, count: number, value: string): void {
    this.nameLabel.setText(name);
    this.count.setText(count > 1 ? `×${count}` : '');
    this.value.setText(value);
  }
}

/** A titled table of the top processes, with a fixed number of rows. */
export class ProcessTable extends St.BoxLayout {
  static {
    GObject.registerClass({ GTypeName: gtypeName('ProcessTable') }, this);
  }

  private readonly rows: ProcessRow[] = [];
  private readonly empty: St.Label;

  /** `rowCount`: `TOP_PROCESSES` in dropdown.ts, the same for every configuration. */
  constructor(title: string, rowCount: number) {
    super({ style_class: 'g-stats-process-table', orientation: Clutter.Orientation.VERTICAL });
    this.add_child(
      new St.Label({ text: title, style_class: 'g-stats-table-title', opacity: DIM_OPACITY }),
    );
    this.empty = new St.Label({
      text: 'Measuring…',
      style_class: 'g-stats-row-label',
      opacity: DIM_OPACITY,
    });
    this.add_child(this.empty);
    for (let i = 0; i < rowCount; i++) {
      const row = new ProcessRow();
      this.rows.push(row);
      this.add_child(row);
    }
  }

  update(processes: readonly ProcessUsage[], format: (p: ProcessUsage) => string): void {
    this.empty.visible = processes.length === 0;
    this.rows.forEach((row, i) => {
      const process = processes[i];
      row.visible = process !== undefined;
      if (process) {
        row.setProcess(process.name, process.count, format(process));
      }
    });
  }
}

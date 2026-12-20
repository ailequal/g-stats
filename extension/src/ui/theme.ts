// Theme helpers. The widgets never hard-code colors: they take the CSS foreground color of
// the panel (inherited through the theme node), so light, dark and high-contrast panels work.

import type St from 'gi://St';

/** An `rgba()` CSS color string for the widget's foreground color, scaled by `opacity`. */
export function foregroundCss(widget: St.Widget, opacity = 1): string {
  const c = widget.get_theme_node().get_foreground_color();
  const alpha = ((c.alpha / 255) * opacity).toFixed(3);
  return `rgba(${c.red},${c.green},${c.blue},${alpha})`;
}

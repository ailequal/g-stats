import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import {
  ARROW_IDLE_OPACITY,
  arrowOpacity,
  barChartWidth,
  barColumns,
  barFrameInset,
  barFrameWidth,
  barRects,
  barsKey,
  dotOpacity,
} from './geometry.ts';

describe('barChartWidth', () => {
  it('follows the Stats steps', () => {
    assert.deepEqual(
      [0, 1, 2, 3, 4, 5, 8, 9, 12, 16, 32, 33].map(barChartWidth),
      [10, 10, 22, 30, 30, 40, 40, 50, 50, 76, 84, 118],
    );
  });
});

describe('barColumns', () => {
  it('gives every bar the same width, the total closest to the width asked for', () => {
    // 26 px for 4 bars and 3 gaps: 5.75 px each, so 6 px bars and 27 px in all.
    assert.deepEqual(barColumns(4, 26), { bar: 6, gap: 1, total: 27 });
    // 36 px for 8 bars: 3.6 px each, so 4 px bars and 39 px in all.
    assert.deepEqual(barColumns(8, 36), { bar: 4, gap: 1, total: 39 });
    // One bar: no gap is drawn, whatever the gap setting.
    assert.deepEqual(barColumns(1, 6), { bar: 6, gap: 1, total: 6 });
  });

  it('drops the gaps when they would leave less than a pixel per bar', () => {
    assert.deepEqual(barColumns(4, 4), { bar: 1, gap: 0, total: 4 });
  });

  it('returns nothing for no bars or no width', () => {
    assert.deepEqual(barColumns(0, 30), { bar: 0, gap: 0, total: 0 });
    assert.deepEqual(barColumns(3, 0), { bar: 0, gap: 0, total: 0 });
  });
});

describe('barFrameWidth', () => {
  it('stays within a few pixels of the Stats steps', () => {
    for (const scale of [1, 1.25, 1.5, 2]) {
      for (let count = 1; count <= 64; count++) {
        const diff = Math.abs(barFrameWidth(count, scale) - barChartWidth(count));
        // At most half a bar per bar and gap on each side of the step, in logical pixels.
        assert.ok(diff <= count / scale, `${count} bars at ${scale}: off by ${diff}`);
      }
    }
  });

  it('fits equal bars at 100 %', () => {
    // 10 px: one 6 px bar inside a 1 px border and 1 px of air on each side. 4 bars of 6 px
    // (27 px) need 31 px instead of Stats' 30; 8 bars of 4 px (39 px) need 43 instead of 40.
    assert.equal(barFrameWidth(1, 1), 10);
    assert.equal(barFrameWidth(4, 1), 31);
    assert.equal(barFrameWidth(8, 1), 43);
  });

  it('keeps the Stats width when there are no bars yet', () => {
    assert.equal(barFrameWidth(0, 1), barChartWidth(0));
  });
});

describe('barRects', () => {
  it('splits the width into equal bars with one-pixel gaps, growing from the bottom', () => {
    // 29 px for 3 bars and 2 gaps: 9 px bars.
    const rects = barRects([0, 0.5, 1], 29, 20);
    assert.deepEqual(rects, [
      { x: 0, y: 20, width: 9, height: 0 },
      { x: 10, y: 10, width: 9, height: 10 },
      { x: 20, y: 0, width: 9, height: 20 },
    ]);
  });

  it('fills a frame sized by barFrameWidth exactly, with equal bars on whole device pixels', () => {
    for (const scale of [1, 1.25, 1.5, 2]) {
      for (let count = 1; count <= 16; count++) {
        const inset = barFrameInset(scale);
        const inner = barFrameWidth(count, scale) - 2 * inset;
        const rects = barRects(Array(count).fill(0.37), inner, 22, scale);
        assert.equal(rects.length, count);
        const widths = new Set(rects.map((r) => Math.round(r.width * scale)));
        assert.equal(widths.size, 1, `${count} bars at ${scale}: widths ${[...widths]}`);
        for (const r of rects) {
          for (const edge of [r.x, r.x + r.width, r.y, r.y + r.height]) {
            const device = edge * scale;
            assert.ok(
              Math.abs(device - Math.round(device)) < 1e-9,
              `edge ${edge} at scale ${scale}`,
            );
          }
        }
        const first = rects[0];
        const last = rects.at(-1);
        assert.ok(first && Math.abs(first.x) < 1e-9, `${count} bars at ${scale} start at 0`);
        assert.ok(
          last && Math.abs((last.x + last.width - inner) * scale) < 1e-9,
          `${count} bars at ${scale} end at the frame edge`,
        );
      }
    }
  });

  it('centers the bars in a width they do not fill', () => {
    // 30 px for 3 bars: 9 px bars, 29 px in all; the pixel left over stays after the last bar.
    const rects = barRects([1, 1, 1], 30, 10);
    assert.deepEqual(
      rects.map((r) => [r.x, r.width]),
      [
        [0, 9],
        [10, 9],
        [20, 9],
      ],
    );
  });

  it('drops the gaps when bars would not fit', () => {
    const rects = barRects([1, 1, 1, 1], 4, 10);
    assert.deepEqual(
      rects.map((r) => r.width),
      [1, 1, 1, 1],
    );
  });

  it('clamps bad values', () => {
    const rects = barRects([-1, 2, Number.NaN], 10, 10);
    assert.deepEqual(
      rects.map((r) => r.height),
      [0, 10, 0],
    );
  });

  it('returns nothing for empty input or size', () => {
    assert.deepEqual(barRects([], 10, 10), []);
    assert.deepEqual(barRects([1], 0, 10), []);
  });
});

describe('barsKey', () => {
  it('changes only when a bar changes by a whole pixel', () => {
    assert.equal(barsKey([0.5, 0.25], 20), barsKey([0.51, 0.24], 20));
    assert.notEqual(barsKey([0.5], 20), barsKey([0.6], 20));
  });
});

describe('dotOpacity', () => {
  it('is full when idle and dimmed when active', () => {
    assert.equal(dotOpacity('upload', 0), 1);
    assert.equal(dotOpacity('download', 1023), 1);
    assert.ok(dotOpacity('upload', 1024) < 1);
    assert.ok(dotOpacity('download', 50_000) < dotOpacity('upload', 50_000));
    assert.equal(dotOpacity('upload', Number.NaN), 1);
  });
});

describe('arrowOpacity', () => {
  it('lights an arrow only while its direction is active', () => {
    assert.equal(arrowOpacity(0), ARROW_IDLE_OPACITY);
    assert.equal(arrowOpacity(1023), ARROW_IDLE_OPACITY);
    assert.equal(arrowOpacity(1024), 1);
    assert.equal(arrowOpacity(Number.NaN), ARROW_IDLE_OPACITY);
  });
});

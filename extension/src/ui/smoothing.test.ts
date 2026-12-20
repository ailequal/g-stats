import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { BarSmoother, HOLD_MARGIN_PX, holdPixels } from './smoothing.ts';

const near = (a: number, b: number, eps = 1e-9) =>
  assert.ok(Math.abs(a - b) <= eps, `${a} is not within ${eps} of ${b}`);

describe('BarSmoother', () => {
  it('shows the first sample as is', () => {
    assert.deepEqual(new BarSmoother().step([0.2, 0.9], 1), [0.2, 0.9]);
  });

  it('rises fast and falls slowly (1 s steps: 70 % and 50 % of the gap)', () => {
    const s = new BarSmoother();
    s.step([0.1], 1);
    near(s.step([1], 1)[0] ?? NaN, 0.1 + 0.7 * 0.9);
    const s2 = new BarSmoother();
    s2.step([0.9], 1);
    near(s2.step([0.1], 1)[0] ?? NaN, 0.9 - 0.5 * 0.8);
  });

  it('shows a one-second spike at about 70 % and reaches a sustained load within 3 s', () => {
    const s = new BarSmoother();
    s.step([0.05], 1);
    const spike = s.step([1], 1)[0] ?? NaN;
    assert.ok(spike > 0.7 && spike < 0.75, `spike shown at ${spike}`);
    s.step([1], 1);
    const third = s.step([1], 1)[0] ?? NaN;
    assert.ok(third > 0.97, `after 3 s: ${third}`);
  });

  it('behaves the same whatever the interval (two 1 s steps = one 2 s step)', () => {
    const a = new BarSmoother();
    a.step([0.2], 1);
    a.step([0.8], 1);
    const twoSteps = a.step([0.8], 1)[0] ?? NaN;
    const b = new BarSmoother();
    b.step([0.2], 1);
    near(b.step([0.8], 2)[0] ?? NaN, twoSteps);
  });

  it('starts over when the number of bars changes, and clamps garbage', () => {
    const s = new BarSmoother();
    s.step([0.5, 0.5], 1);
    assert.deepEqual(s.step([0.1, 0.2, 0.3, 0.4], 1), [0.1, 0.2, 0.3, 0.4]);
    assert.deepEqual(new BarSmoother().step([Number.NaN, 2, -1], 1), [0, 1, 0]);
  });
});

describe('holdPixels', () => {
  it('rounds when there is nothing to hold', () => {
    assert.deepEqual(holdPixels([2.4, 2.6, 0], null), [2, 3, 0]);
  });

  it('keeps a height until the value is clearly past the next boundary', () => {
    const edge = 0.5 + HOLD_MARGIN_PX;
    // Held at 3 px: values up to 3.75 and down to 2.25 keep it.
    assert.deepEqual(holdPixels([3 + edge - 0.01, 3 - edge + 0.01], [3, 3]), [3, 3]);
    assert.deepEqual(holdPixels([3 + edge + 0.01, 3 - edge - 0.01], [3, 3]), [4, 2]);
  });

  it('ignores a held state for another number of bars', () => {
    assert.deepEqual(holdPixels([5.6], [5, 5]), [6]);
  });
});

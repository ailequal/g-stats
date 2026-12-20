import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { History, niceScale } from './history.ts';

describe('History', () => {
  it('keeps the newest values, oldest first, padded with null', () => {
    const h = new History(3);
    assert.deepEqual(h.toArray(), [null, null, null]);
    h.push(1);
    h.push(2);
    assert.deepEqual(h.toArray(), [null, 1, 2]);
    h.push(3);
    h.push(4);
    assert.deepEqual(h.toArray(), [2, 3, 4]);
    assert.equal(h.length, 3);
    assert.equal(h.max(), 4);
  });

  it('keeps gaps and clears', () => {
    const h = new History(2);
    h.push(null);
    h.push(5);
    assert.deepEqual(h.toArray(), [null, 5]);
    h.clear();
    assert.deepEqual(h.toArray(), [null, null]);
    assert.equal(h.max(), 0);
  });
});

describe('niceScale', () => {
  it('rounds up to 1, 2 or 5 times a power of ten', () => {
    assert.equal(niceScale(0), 10_000);
    assert.equal(niceScale(12_000), 20_000);
    assert.equal(niceScale(340_000), 500_000);
    assert.equal(niceScale(1_000_000), 1_000_000);
    assert.equal(niceScale(1_000_001), 2_000_000);
    assert.equal(niceScale(7_000_000), 10_000_000);
  });
});

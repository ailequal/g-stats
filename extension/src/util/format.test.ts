import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import {
  formatBytes,
  formatDuration,
  formatFrequency,
  formatHistoryWindow,
  formatLoad,
  formatPercent,
  formatPressure,
  formatRate,
  formatRpm,
  formatShare,
  formatSignal,
  formatTemperature,
} from './format.ts';

describe('formatRate', () => {
  it('shows whole KB/s below 1 MB/s', () => {
    assert.equal(formatRate(0), '0 KB/s');
    assert.equal(formatRate(499), '0 KB/s');
    assert.equal(formatRate(1_400), '1 KB/s');
    assert.equal(formatRate(340_000), '340 KB/s');
    assert.equal(formatRate(999_400), '999 KB/s');
  });

  it('switches to one decimal from 1 MB/s', () => {
    assert.equal(formatRate(1_000_000), '1.0 MB/s');
    assert.equal(formatRate(1_250_000), '1.3 MB/s');
    assert.equal(formatRate(12_300_000), '12 MB/s');
    assert.equal(formatRate(2_500_000_000), '2.5 GB/s');
  });

  it('does not print 10.0 when rounding up', () => {
    assert.equal(formatRate(9_960_000), '10 MB/s');
  });

  it('treats invalid input as zero', () => {
    assert.equal(formatRate(Number.NaN), '0 KB/s');
    assert.equal(formatRate(-5), '0 KB/s');
  });
});

describe('formatBytes', () => {
  it('uses decimal units', () => {
    assert.equal(formatBytes(512), '512 B');
    assert.equal(formatBytes(64_000), '64 KB');
    assert.equal(formatBytes(7_400_000_000), '7.4 GB');
    assert.equal(formatBytes(16_000_000_000), '16 GB');
  });
});

describe('formatPercent', () => {
  it('rounds and clamps', () => {
    assert.equal(formatPercent(0.476), '48%');
    assert.equal(formatPercent(1.2), '100%');
    assert.equal(formatPercent(-1), '0%');
  });
});

describe('formatTemperature', () => {
  it('converts and rounds', () => {
    assert.equal(formatTemperature(40.4, 'celsius'), '40°');
    assert.equal(formatTemperature(40, 'fahrenheit'), '104°');
    assert.equal(formatTemperature(Number.NaN, 'celsius'), '–°');
  });

  it('spells out the unit when asked', () => {
    assert.equal(formatTemperature(44.4, 'celsius', true), '44 °C');
    assert.equal(formatTemperature(44, 'fahrenheit', true), '111 °F');
  });
});

describe('dropdown formatters', () => {
  it('formats frequency, load and fan speed', () => {
    assert.equal(formatFrequency(899), '0.9 GHz');
    assert.equal(formatFrequency(4200), '4.2 GHz');
    assert.equal(formatLoad([4.471, 2.8, 3.87]), '4.47  2.80  3.87');
    assert.equal(formatRpm(4083.6), '4084 RPM');
  });

  it('formats durations with two units', () => {
    assert.equal(formatDuration(45), '45 s');
    assert.equal(formatDuration(720), '12 min');
    assert.equal(formatDuration(3_600), '1 h');
    assert.equal(formatDuration(33_453), '9 h 17 min');
    assert.equal(formatDuration(273_600), '3 d 4 h');
    assert.equal(formatDuration(-5), '0 s');
  });

  it('describes Wi-Fi signal quality', () => {
    assert.equal(formatSignal(-49), '-49 dBm · Excellent');
    assert.equal(formatSignal(-60), '-60 dBm · Good');
    assert.equal(formatSignal(-65), '-65 dBm · Fair');
    assert.equal(formatSignal(-80), '-80 dBm · Weak');
  });
});

describe('formatShare and formatPressure', () => {
  it('keeps a decimal for small shares', () => {
    assert.equal(formatShare(0.025), '2.5%');
    assert.equal(formatShare(0.301), '30%');
    assert.equal(formatShare(0), '0.0%');
  });

  it('describes memory pressure in words', () => {
    assert.equal(formatPressure(0), 'Normal');
    assert.equal(formatPressure(4.2), 'Moderate · 4%');
    assert.equal(formatPressure(23), 'High · 23%');
  });
});

describe('formatHistoryWindow', () => {
  it('describes the span of 60 samples at common intervals', () => {
    assert.equal(formatHistoryWindow(60 * 0.25), 'Last 15 s');
    assert.equal(formatHistoryWindow(60 * 1), 'Last minute');
    assert.equal(formatHistoryWindow(60 * 1.5), 'Last 2 minutes');
    assert.equal(formatHistoryWindow(60 * 2), 'Last 2 minutes');
    assert.equal(formatHistoryWindow(60 * 10), 'Last 10 minutes');
  });
});

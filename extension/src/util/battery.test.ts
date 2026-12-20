import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import {
  type BatteryDevice,
  type DisplayDevice,
  batteryInfo,
  cyclesText,
  formatWatts,
  healthText,
  powerText,
  timeText,
  widgetText,
} from './battery.ts';

// The reference ThinkPad, discharging (values read from UPower on 2026-12-18).
const display: DisplayDevice = {
  isPresent: true,
  type: 2,
  state: 2,
  percentage: 61,
  energyRate: 10.694,
  timeToEmpty: 9402,
  timeToFull: 0,
};
const bat0: BatteryDevice = { energyFull: 45.69, energyFullDesign: 57.02, chargeCycles: 313 };

describe('batteryInfo', () => {
  it('reads a discharging laptop', () => {
    const info = batteryInfo(display, [bat0]);
    assert.ok(info);
    assert.equal(info.state, 'discharging');
    assert.equal(info.level, 0.61);
    assert.equal(info.watts, 10.694);
    assert.equal(info.secondsLeft, 9402);
    assert.deepEqual(info.cycles, [313]);
    assert.equal(widgetText(info), '10.7 W');
    assert.equal(powerText(info), '10.7 W from battery');
    assert.equal(timeText(info), '2 h 36 min left');
    assert.equal(healthText(info), '80% · 45.7 of 57.0 Wh');
    assert.equal(cyclesText(info), '313');
  });

  it('is null without a battery (desktop: DisplayDevice not present)', () => {
    assert.equal(batteryInfo({ ...display, isPresent: false, type: 0 }, []), null);
    assert.equal(widgetText(null), null);
  });

  it('reads charging, with the time until full', () => {
    const info = batteryInfo({ ...display, state: 1, energyRate: 25, timeToFull: 3900 }, [bat0]);
    assert.ok(info);
    assert.equal(widgetText(info), '+25.0 W');
    assert.equal(powerText(info), 'Charging at 25.0 W');
    assert.equal(timeText(info), '1 h 5 min until full');
  });

  it('shows AC when plugged in and not charging (charge thresholds) or full', () => {
    for (const [state, text] of [
      [5, 'Plugged in, not charging'],
      [4, 'Plugged in, fully charged'],
    ] as const) {
      const info = batteryInfo({ ...display, state, energyRate: 0 }, [bat0]);
      assert.ok(info);
      assert.equal(info.watts, null);
      assert.equal(info.secondsLeft, null);
      assert.equal(widgetText(info), 'AC');
      assert.equal(powerText(info), text);
      assert.equal(timeText(info), '–');
    }
  });

  it('hides what UPower does not know', () => {
    const info = batteryInfo({ ...display, energyRate: 0, timeToEmpty: 0 }, [
      { energyFull: 0, energyFullDesign: 0, chargeCycles: -1 },
    ]);
    assert.ok(info);
    assert.equal(info.watts, null);
    assert.equal(widgetText(info), '– W');
    assert.equal(powerText(info), 'On battery');
    assert.equal(timeText(info), '–');
    assert.equal(healthText(info), null);
    assert.equal(cyclesText(info), null);
  });

  it('combines two batteries, weighting health by capacity', () => {
    const info = batteryInfo(display, [
      bat0,
      { energyFull: 22, energyFullDesign: 23.5, chargeCycles: 120 },
    ]);
    assert.ok(info);
    assert.equal(healthText(info), '84% · 67.7 of 80.5 Wh');
    assert.equal(cyclesText(info), '313 · 120');
  });

  it('caps a new battery above its design capacity at 100 %', () => {
    const info = batteryInfo(display, [{ energyFull: 58, energyFullDesign: 57, chargeCycles: 2 }]);
    assert.ok(info);
    assert.equal(healthText(info), '100% · 58.0 of 57.0 Wh');
  });
});

describe('formatWatts', () => {
  it('keeps one decimal below 100 W', () => {
    assert.equal(formatWatts(8.304), '8.3 W');
    assert.equal(formatWatts(99.9), '99.9 W');
    assert.equal(formatWatts(112.4), '112 W');
  });
});

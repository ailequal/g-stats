import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import { ERROR_LOG_INTERVAL_MS, MessageGuard } from './guard.ts';

function fail(): never {
  throw new Error('again');
}

describe('MessageGuard', () => {
  it('runs the handler and logs nothing when it succeeds', () => {
    const logged: string[] = [];
    let ran = 0;
    new MessageGuard((m) => logged.push(m)).run(() => ran++);
    assert.equal(ran, 1);
    assert.deepEqual(logged, []);
  });

  it('logs an exception instead of letting it escape', () => {
    const logged: string[] = [];
    const guard = new MessageGuard((m) => logged.push(m));
    assert.doesNotThrow(() =>
      guard.run(() => {
        throw new TypeError('cpu is undefined');
      }),
    );
    assert.equal(logged.length, 1);
    assert.match(
      logged[0] ?? '',
      /^\[g-stats\] error while handling a daemon message: cpu is undefined/,
    );
  });

  it('keeps handling the messages after a failing one', () => {
    const handled: number[] = [];
    const guard = new MessageGuard(() => {});
    for (const seq of [1, 2, 3, 4]) {
      guard.run(() => {
        if (seq === 2) throw new Error('boom');
        handled.push(seq);
      });
    }
    assert.deepEqual(handled, [1, 3, 4]);
  });

  it('logs a repeating error at most once a minute, with the count in between', () => {
    const logged: string[] = [];
    let now = 0;
    const guard = new MessageGuard(
      (m) => logged.push(m),
      () => now,
    );
    for (let tick = 0; tick < 60; tick++) {
      now = tick * 1000;
      guard.run(fail);
    }
    assert.equal(logged.length, 1);
    now = ERROR_LOG_INTERVAL_MS;
    guard.run(fail);
    assert.equal(logged.length, 2);
    assert.match(logged[1] ?? '', /\(59 more since the last report\)/);
  });

  it('reports values thrown that are not errors', () => {
    const logged: string[] = [];
    new MessageGuard((m) => logged.push(m)).run(() => {
      throw 'plain string';
    });
    assert.match(logged[0] ?? '', /plain string$/);
  });
});

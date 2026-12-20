// Keeps one failing message from stopping the daemon client's read loop. No `gi://` imports:
// unit-tested under Node.
//
// The client reads the daemon's output one line at a time and asks for the next line only
// after handling the current one. An exception while handling a line (a bug in a widget, a
// value the UI did not expect) would skip that request, and g-stats would freeze on its last
// values without any sign. Each line is therefore handled through `run()`, which logs the
// error and returns, so the next line is still read.

/** Errors are logged at most this often (the same bug would otherwise log once per tick). */
export const ERROR_LOG_INTERVAL_MS = 60_000;

export class MessageGuard {
  private readonly log: (message: string) => void;
  private readonly now: () => number;
  private lastLogged: number | null = null;
  private suppressed = 0;

  /** `log` writes one line; `now` gives milliseconds (injectable for tests). */
  constructor(log: (message: string) => void, now: () => number = Date.now) {
    this.log = log;
    this.now = now;
  }

  /** Runs `handle`; an exception is logged (rate-limited) instead of propagating. */
  run(handle: () => void): void {
    try {
      handle();
    } catch (error) {
      this.report(error);
    }
  }

  private report(error: unknown): void {
    const now = this.now();
    if (this.lastLogged !== null && now - this.lastLogged < ERROR_LOG_INTERVAL_MS) {
      this.suppressed++;
      return;
    }
    const detail =
      error instanceof Error ? `${error.message}\n${error.stack ?? ''}` : String(error);
    const more = this.suppressed > 0 ? ` (${this.suppressed} more since the last report)` : '';
    this.log(`[g-stats] error while handling a daemon message${more}: ${detail.trimEnd()}`);
    this.lastLogged = now;
    this.suppressed = 0;
  }
}

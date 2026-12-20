// Owns the g-stats-daemon child process: spawns it, reads its JSON lines, writes commands,
// and restarts it with a backoff if it dies unexpectedly. See docs/protocol.md.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import type { ClientMessage } from '../generated/ClientMessage.ts';
import type { DaemonMessage } from '../generated/DaemonMessage.ts';
import { MessageGuard } from '../util/guard.ts';

/** Protocol version this extension speaks (`PROTOCOL_VERSION` in crates/protocol). */
export const PROTOCOL_VERSION = 1;

/** Restart delays after unexpected exits, in seconds; the last one repeats. */
const RESTART_BACKOFF_S = [1, 2, 5, 10, 30];
/** Give up after this many crashes within CRASH_WINDOW_S. */
const MAX_CRASHES = 5;
const CRASH_WINDOW_S = 120;

export type DaemonStatus =
  | { state: 'starting' }
  | { state: 'running' }
  | { state: 'restarting'; reason: string }
  | { state: 'failed'; reason: string };

export interface DaemonClientCallbacks {
  onMessage(message: DaemonMessage): void;
  onStatus(status: DaemonStatus): void;
}

export class DaemonClient {
  private readonly argv: string[];
  private readonly callbacks: DaemonClientCallbacks;

  private proc: Gio.Subprocess | null = null;
  private stdin: Gio.OutputStream | null = null;
  private stdout: Gio.DataInputStream | null = null;
  private cancellable: Gio.Cancellable | null = null;
  private restartSource = 0;
  private crashTimes: number[] = [];
  private writeQueue: Uint8Array[] = [];
  private writing = false;
  private readonly encoder = new TextEncoder();
  /** Logs an exception while handling a line, so the next line is still read. */
  private readonly guard = new MessageGuard((message) => console.error(message));

  constructor(binaryPath: string, callbacks: DaemonClientCallbacks) {
    this.argv = [binaryPath];
    this.callbacks = callbacks;
  }

  start(): void {
    if (this.proc) {
      return;
    }
    this.callbacks.onStatus({ state: 'starting' });
    const cancellable = new Gio.Cancellable();
    let proc: Gio.Subprocess;
    try {
      // stderr is inherited, so daemon diagnostics land in the gnome-shell journal.
      proc = Gio.Subprocess.new(
        this.argv,
        Gio.SubprocessFlags.STDIN_PIPE | Gio.SubprocessFlags.STDOUT_PIPE,
      );
    } catch (error) {
      this.handleExit(`could not start ${this.argv[0]}: ${String(error)}`);
      return;
    }

    this.proc = proc;
    this.cancellable = cancellable;
    this.stdin = proc.get_stdin_pipe();
    const stdout = proc.get_stdout_pipe();
    this.stdout = stdout
      ? new Gio.DataInputStream({ base_stream: stdout, close_base_stream: true })
      : null;

    proc.wait_async(cancellable, (_source, result) => {
      try {
        proc.wait_finish(result);
      } catch {
        // Cancelled by stop(); nothing to do.
        return;
      }
      if (this.proc !== proc) {
        return;
      }
      const reason = proc.get_if_exited()
        ? `exited with status ${proc.get_exit_status()}`
        : `killed by signal ${proc.get_term_sig()}`;
      this.cleanup();
      this.handleExit(reason);
    });

    this.readNextLine();
  }

  /** Stops the daemon (if running) and any pending restart. Safe to call repeatedly. */
  stop(): void {
    if (this.restartSource) {
      GLib.source_remove(this.restartSource);
      this.restartSource = 0;
    }
    const proc = this.proc;
    this.cleanup();
    // Closing stdin (in cleanup) already makes the daemon exit; the signal covers a daemon
    // that is stuck, so it never outlives the extension.
    proc?.send_signal(15 /* SIGTERM */);
  }

  /** Queues a command for the daemon. Dropped silently if it is not running. */
  send(message: ClientMessage): void {
    if (!this.stdin) {
      return;
    }
    this.writeQueue.push(this.encoder.encode(`${JSON.stringify(message)}\n`));
    this.flushQueue();
  }

  private flushQueue(): void {
    const stdin = this.stdin;
    const chunk = this.writeQueue[0];
    if (this.writing || !stdin || !chunk) {
      return;
    }
    this.writing = true;
    stdin.write_all_async(chunk, GLib.PRIORITY_DEFAULT, this.cancellable, (_source, result) => {
      this.writing = false;
      try {
        stdin.write_all_finish(result);
        this.writeQueue.shift();
        this.flushQueue();
      } catch (error) {
        // Broken pipe or cancellation: the exit handler takes care of the rest.
        this.writeQueue = [];
        if (!isCancelled(error)) {
          console.warn(`[g-stats] failed to write to daemon: ${String(error)}`);
        }
      }
    });
  }

  private readNextLine(): void {
    const stdout = this.stdout;
    if (!stdout) {
      return;
    }
    stdout.read_line_async(GLib.PRIORITY_DEFAULT, this.cancellable, (_source, result) => {
      let line: string | null;
      try {
        [line] = stdout.read_line_finish_utf8(result);
      } catch (error) {
        if (!isCancelled(error)) {
          console.warn(`[g-stats] failed to read from daemon: ${String(error)}`);
        }
        closeQuietly(stdout);
        return;
      }
      if (line === null) {
        // EOF: the process is exiting; wait_async reports why.
        closeQuietly(stdout);
        return;
      }
      // Guarded: an exception here must not skip the next read (g-stats would freeze).
      const text = line;
      this.guard.run(() => this.dispatch(text));
      this.readNextLine();
    });
  }

  private dispatch(line: string): void {
    let message: DaemonMessage;
    try {
      message = JSON.parse(line) as DaemonMessage;
    } catch {
      console.warn(`[g-stats] ignoring malformed daemon output: ${line.slice(0, 200)}`);
      return;
    }
    if (message.type === 'hello') {
      if (message.protocol !== PROTOCOL_VERSION) {
        this.stop();
        this.callbacks.onStatus({
          state: 'failed',
          reason: `daemon speaks protocol ${message.protocol}, extension expects ${PROTOCOL_VERSION}; reinstall both together`,
        });
        return;
      }
      this.callbacks.onStatus({ state: 'running' });
    }
    this.callbacks.onMessage(message);
  }

  private handleExit(reason: string): void {
    const now = GLib.get_monotonic_time() / 1_000_000;
    this.crashTimes = this.crashTimes.filter((t) => now - t < CRASH_WINDOW_S);
    this.crashTimes.push(now);
    if (this.crashTimes.length > MAX_CRASHES) {
      console.error(`[g-stats] daemon ${reason}; giving up after ${MAX_CRASHES} restarts`);
      this.callbacks.onStatus({ state: 'failed', reason });
      return;
    }
    const delay =
      RESTART_BACKOFF_S[Math.min(this.crashTimes.length - 1, RESTART_BACKOFF_S.length - 1)] ?? 30;
    console.warn(`[g-stats] daemon ${reason}; restarting in ${delay}s`);
    this.callbacks.onStatus({ state: 'restarting', reason });
    this.restartSource = GLib.timeout_add_seconds(GLib.PRIORITY_DEFAULT, delay, () => {
      this.restartSource = 0;
      this.start();
      return GLib.SOURCE_REMOVE;
    });
  }

  private cleanup(): void {
    this.cancellable?.cancel();
    this.cancellable = null;
    try {
      this.stdin?.close(null);
    } catch {
      // Already closed.
    }
    this.stdin = null;
    this.stdout = null;
    this.proc = null;
    this.writeQueue = [];
    this.writing = false;
  }
}

/**
 * Closes the daemon's output pipe once reading has ended. Done here, in the read callback,
 * because a stream cannot be closed while a read is still pending (as it is in stop()).
 */
function closeQuietly(stream: Gio.InputStream): void {
  try {
    stream.close(null);
  } catch {
    // Already closed.
  }
}

function isCancelled(error: unknown): boolean {
  return error instanceof GLib.Error && error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED);
}

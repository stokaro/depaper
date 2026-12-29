/** The changes that run on the server. Each one gets a notice about its end. */

import type { LiveMessage } from '../../api/live.ts';
import { type Failures, liveFailures, type Notes } from './pages.ts';

/** Milliseconds. A change that is done by then gets only one notice. */
const patience = 500;
/** Seconds between two questions without the live connection. */
const pauses = [1, 2, 4, 8, 15];
/** So many ends are kept for an answer that is still on its way. */
const mostEarly = 20;

export interface End {
  isDone: boolean;
  /** Why the server has changed nothing. */
  error: string;
  /** Only the task has them, and not the message about the end. */
  notes?: Notes;
  /** The live message can name a few failures even without the right to see tasks. */
  failures?: Failures;
}

/** What the changes need from the page. A `Job` says what a notice has to name. */
export interface Surroundings<Job> {
  /** Whether the live connection tells about the end. */
  isLive: () => boolean;
  /** Asks for a task. Nothing comes back while it runs. Without this function, the user may not see tasks. */
  ask: ((taskId: string) => Promise<End | undefined>) | undefined;
  /** Says that the server is at work. The result takes the notice away. */
  tellWaiting: (job: Job) => () => void;
  /**
   * Without an end, nobody tells this page how it went. It can take a while when something has to be asked first,
   * and the notice about the wait stays until then.
   */
  tellEnd: (job: Job, end: End | undefined, taskId: string) => void | Promise<void>;
}

interface Running<Job> {
  job: Job;
  endWaiting?: () => void;
  timers: ReturnType<typeof setTimeout>[];
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null;

export class Operations<Job> {
  readonly #running = new Map<string, Running<Job>>();
  /** The message about the end can be faster than the answer to the request. */
  readonly #early = new Map<string, End>();
  readonly #around: () => Surroundings<Job>;

  constructor(around: () => Surroundings<Job>) {
    this.#around = around;
  }

  hear({ type, data }: LiveMessage): void {
    if (type !== 'bulk_operation_status' || !isObject(data)) return;
    const taskId = String(data.task_id);
    const end: End = { isDone: data.status === 'success', error: String(data.error ?? '') };
    if (!end.isDone && isObject(data.page_failures)) {
      const failures = liveFailures(data.page_failures);
      if (failures) end.failures = failures;
    }
    if (this.#running.has(taskId)) return void this.#finish(taskId, end);
    this.#early.set(taskId, end);
    const [oldest] = this.#early.keys();
    if (this.#early.size > mostEarly && oldest !== undefined) this.#early.delete(oldest);
  }

  /** The server has taken the change. */
  start(taskId: string, job: Job): void {
    const running: Running<Job> = { job, timers: [] };
    this.#running.set(taskId, running);
    running.timers.push(
      setTimeout(() => {
        running.endWaiting = this.#around().tellWaiting(job);
      }, patience),
    );
    const early = this.#early.get(taskId);
    this.#early.delete(taskId);
    if (early) void this.#finish(taskId, early);
    else if (!this.#around().isLive()) void this.#watch(taskId);
  }

  /** The connection has begun or ended, and no message tells what happened between. */
  change(): void {
    for (const taskId of this.#running.keys()) void this.#watch(taskId);
  }

  /** Asks until the end, or until the live connection is back. */
  async #watch(taskId: string, attempt = 0): Promise<void> {
    const running = this.#running.get(taskId);
    if (!running) return;
    const { ask, isLive } = this.#around();
    if (!ask) return this.#finish(taskId, undefined);
    // The frame says that the server is away. The next question comes in any case.
    const end = await ask(taskId).catch(() => undefined);
    if (this.#running.get(taskId) !== running) return;
    if (end) return this.#finish(taskId, end);
    if (isLive() && attempt > 0) return;
    const pause = pauses[Math.min(attempt, pauses.length - 1)] ?? 15;
    running.timers.push(setTimeout(() => void this.#watch(taskId, attempt + 1), pause * 1000));
  }

  async #finish(taskId: string, end: End | undefined): Promise<void> {
    const running = this.#running.get(taskId);
    if (!running) return;
    this.#running.delete(taskId);
    running.timers.forEach(clearTimeout);
    try {
      await this.#around().tellEnd(running.job, end, taskId);
    } finally {
      running.endWaiting?.();
    }
  }
}

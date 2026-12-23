import type { Document, Task } from '../api/client.ts';
import { RequestError } from '../api/failure.ts';
import { type Outcome, outcomeOf, refusalOf } from './outcome.ts';

export type Step =
  /** Other files are sent first. */
  | 'queued'
  | 'sending'
  /** The connection was lost or the session ended. It goes on by itself. */
  | 'interrupted'
  /** The file has left this browser, but the answer of the server got lost. */
  | 'unknown'
  /** The server has the file and works on other ones first. */
  | 'waiting'
  | 'working'
  /** The user may not see tasks, so nobody can say how it went on. */
  | 'handed-over'
  | 'done'
  | 'failed';

export interface Upload {
  readonly id: number;
  readonly name: string;
  readonly step: Step;
  /** How much of the file has left this browser, from 0 to 1. */
  readonly sent: number;
  readonly outcome?: Outcome;
  /** Whether the user can send the same file again from here. */
  readonly canRepeat: boolean;
}

/** Nothing more happens by itself, or nobody can say what. The user can remove it from the list. */
export const isFinished = ({ step }: Upload): boolean =>
  ['unknown', 'handed-over', 'done', 'failed'].includes(step);

/** What the store needs from the outside. */
export interface UploadServer {
  /**
   * Sends one file and returns the ID of the task. `onSent` tells how much has
   * left the browser. A failure is a RequestError.
   */
  send: (file: File, onSent: (part: number) => void) => Promise<string>;
  /** The newest imports of this user, the newest first. */
  readTasks: (count: number) => Promise<Task[]>;
  readTask: (taskId: string) => Promise<Task | undefined>;
  /** Undefined if the user may not see the document. */
  readDocument: (id: number) => Promise<Document | undefined>;
}

interface Entry {
  upload: Upload;
  /** It is missing for a document that arrived in another way. */
  file?: File;
  taskId?: string;
  attempts: number;
}

/** Files at the same time. More of them would not be faster, and the page needs connections too. */
const transfers = 3;
/** A large file that is lost twice will be lost again. The user decides then. */
const automaticAttempts = 2;
/** Imports in one answer. */
const tasksAtOnce = 50;

/** Milliseconds between two messages to the page. A thousand files change thousands of times. */
const pause = 100;

const isUnfinishedTask = ({ status }: Task) => status === 'pending' || status === 'started';

/**
 * The files that go from this tab to the server, and what the server does with
 * them. Imports of this user that began somewhere else appear here too, for
 * example a mail or a file from another program.
 */
export class UploadStore {
  private entries: readonly Entry[] = [];
  /** Undefined after a change, until somebody asks. */
  private shown: readonly Upload[] | undefined;
  private lastId = 0;
  /** The newest task that was there when the page was opened. Older ones are no news. */
  private newestTask: number | undefined;
  private readonly listeners = new Set<() => void>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private hasNews = false;
  private readonly server: UploadServer;
  private readonly onFinished: (upload: Upload) => void;
  private readonly maySeeTasks: () => boolean;

  constructor(server: UploadServer, onFinished: (upload: Upload) => void, maySeeTasks: () => boolean) {
    this.server = server;
    this.onFinished = onFinished;
    this.maySeeTasks = maySeeTasks;
  }

  /** The list is another one after each change, so React can compare it. The newest file is the first. */
  readonly current = (): readonly Upload[] => {
    this.shown ??= this.entries.map(({ upload }) => upload);
    return this.shown;
  };

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Whether a closed tab would lose a file. */
  hasTransfers(): boolean {
    return this.entries.some(({ upload: { step } }) => ['queued', 'sending', 'interrupted'].includes(step));
  }

  /** Whether the server still works on something that is in the list. */
  hasOpenTasks(): boolean {
    return this.entries.some(({ upload: { step } }) => ['waiting', 'working'].includes(step));
  }

  add(files: readonly File[]): void {
    const added = files.map((file) => this.entry(file.name, 'queued', { file }));
    this.put([...added.reverse(), ...this.entries]);
    this.sendNext();
  }

  /** Sends a file again that has failed. */
  repeat(id: number): void {
    const entry = this.entries.find(({ upload }) => upload.id === id);
    if (!entry?.file || !entry.upload.canRepeat) return;
    entry.attempts = 0;
    entry.upload = { id, name: entry.upload.name, step: 'queued', sent: 0, canRepeat: false };
    this.sendNext();
  }

  /** The server is back, or the user has a session again. */
  resume(): void {
    for (const entry of this.entries) {
      if (entry.upload.step === 'interrupted') this.change(entry, { step: 'queued', sent: 0 });
    }
    this.sendNext();
  }

  /** Without an ID, everything that is finished. An unfinished file stays. */
  dismiss(id?: number): void {
    this.put(
      this.entries.filter(({ upload }) => !isFinished(upload) || (id !== undefined && upload.id !== id)),
    );
  }

  /** Asks the server how the imports go on. One question is enough for many files. */
  async ask(): Promise<void> {
    if (!this.maySeeTasks()) return;
    const open = this.entries.filter(({ taskId, upload }) => taskId && !isFinished(upload));
    const tasks = await this.server.readTasks(tasksAtOnce + open.length);
    const known = new Map(this.entries.flatMap((entry) => (entry.taskId ? [[entry.taskId, entry]] : [])));
    const before = this.newestTask;
    // The server can have a file whose answer is still on its way here. The next question finds the task again.
    const expected = this.entries.filter(({ upload }) => upload.step === 'sending' && upload.sent === 1);
    const isEarly = (task: Task) =>
      !known.has(task.task_id) && expected.some(({ upload }) => upload.name === task.input_data.filename);
    const early = tasks.filter((task) => task.id > (before ?? 0) && isEarly(task)).map(({ id }) => id);
    this.newestTask = Math.min(
      Math.max(before ?? 0, ...tasks.map(({ id }) => id)),
      ...early.map((id) => id - 1),
    );
    // The oldest first, so that the newest ends at the top.
    for (const task of tasks.toReversed()) {
      const entry = known.get(task.task_id);
      // At the start, only an import that is not at its end is news.
      const isNews = before === undefined ? isUnfinishedTask(task) : task.id > before;
      if (entry) await this.follow(entry, task);
      else if (isNews && !isEarly(task)) await this.arrive(task);
    }
    const listed = new Set(tasks.map(({ task_id }) => task_id));
    for (const entry of open) {
      if (!entry.taskId || listed.has(entry.taskId)) continue;
      const task = await this.server.readTask(entry.taskId);
      if (task) await this.follow(entry, task);
    }
  }

  /** A task that this tab does not know. */
  private async arrive(task: Task): Promise<void> {
    const name = task.input_data.filename ?? task.task_id;
    // The answer to an own upload got lost, and this is the file.
    const lost = this.entries.find(({ upload }) => upload.step === 'unknown' && upload.name === name);
    const entry = lost ?? this.entry(name, 'waiting', {});
    entry.taskId = task.task_id;
    if (lost) this.change(lost, { step: 'waiting', canRepeat: false });
    else this.put([entry, ...this.entries]);
    await this.follow(entry, task);
  }

  private async follow(entry: Entry, task: Task): Promise<void> {
    if (isFinished(entry.upload)) return;
    if (isUnfinishedTask(task)) {
      const step = task.status === 'started' ? 'working' : 'waiting';
      if (entry.upload.step !== step) this.change(entry, { step, canRepeat: false });
      return;
    }
    const outcome = await outcomeOf(task, this.server.readDocument);
    this.finish(entry, outcome.kind === 'refused' ? 'failed' : 'done', outcome);
  }

  private sendNext(): void {
    const active = this.entries.filter(({ upload }) => upload.step === 'sending').length;
    // The files at the end of the list came first.
    const next = this.entries.filter(({ upload }) => upload.step === 'queued').toReversed();
    for (const entry of next.slice(0, Math.max(0, transfers - active))) void this.send(entry);
  }

  private async send(entry: Entry): Promise<void> {
    const { file } = entry;
    if (!file) return;
    this.change(entry, { step: 'sending', sent: 0 });
    entry.attempts += 1;
    try {
      // A file that was moved or deleted looks like a lost connection later.
      await file.slice(0, 1).arrayBuffer();
    } catch {
      this.finish(entry, 'failed', { kind: 'refused', reason: 'unreadable' }, true);
      return this.sendNext();
    }
    try {
      entry.taskId = await this.server.send(file, (part) => this.change(entry, { sent: part }));
      if (this.maySeeTasks()) this.change(entry, { step: 'waiting', sent: 1 });
      else this.finish(entry, 'handed-over');
    } catch (error) {
      this.stop(entry, error);
    }
    this.sendNext();
  }

  private stop(entry: Entry, error: unknown): void {
    const kind = error instanceof RequestError ? error.kind : 'broken';
    const isWhole = entry.upload.sent === 1;
    if (kind === 'signed-out') {
      entry.attempts = 0;
      this.change(entry, { step: 'interrupted' });
    } else if (kind === 'away' && isWhole) {
      // The server can have the file. Sending it again could make a second document.
      this.change(entry, { step: 'unknown', canRepeat: true });
    } else if (kind === 'away' && !isWhole && entry.attempts < automaticAttempts) {
      this.change(entry, { step: 'interrupted' });
    } else {
      const canRepeat = kind !== 'refused' && kind !== 'forbidden';
      this.finish(entry, 'failed', refusalOf(error, isWhole), canRepeat);
    }
  }

  private finish(entry: Entry, step: Step, outcome?: Outcome, canRepeat = false): void {
    this.change(entry, { step, canRepeat: canRepeat && !!entry.file, ...(outcome && { outcome }) });
    // The browser may forget a large file now.
    if (!canRepeat) delete entry.file;
    this.onFinished(entry.upload);
  }

  private entry(name: string, step: Step, rest: { file?: File }): Entry {
    this.lastId += 1;
    return {
      ...rest,
      attempts: 0,
      upload: { id: this.lastId, name, step, sent: rest.file ? 0 : 1, canRepeat: false },
    };
  }

  private change(entry: Entry, changes: Partial<Upload>): void {
    entry.upload = { ...entry.upload, ...changes };
    this.put(this.entries);
  }

  private put(entries: readonly Entry[]): void {
    this.entries = entries;
    this.shown = undefined;
    this.hasNews = true;
    if (this.timer === undefined) this.tell();
  }

  /** Tells about the first change at once, and about the next ones together after a pause. */
  private tell(): void {
    this.timer = undefined;
    if (!this.hasNews) return;
    this.hasNews = false;
    this.timer = setTimeout(() => this.tell(), pause);
    for (const listener of this.listeners) listener();
  }
}

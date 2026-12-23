import type { Document } from '../api/client.ts';
import { RequestError } from '../api/failure.ts';
import { type Outcome, outcomeOf, refusalOf } from './outcome.ts';
import type { Task } from './task.ts';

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
  /**
   * The connection broke, so the server has the file or not. This is how often
   * it has answered since then without a task for the file.
   */
  missing?: number | undefined;
  /** A new task with this name came during the transfer. It can belong to this file or to another program. */
  hasNamesake?: boolean;
}

/** Files at the same time. More of them would not be faster, and the page needs connections too. */
const transfers = 3;
/** A large file that is lost twice will be lost again. The user decides then. */
const automaticAttempts = 2;
/** Between the last byte and the task, the server needs a moment. So its first answer is no proof. */
const answersWithoutTask = 2;
/** Imports in one answer. */
const tasksAtOnce = 50;

/** Milliseconds between two messages to the page. A thousand files change thousands of times. */
const pause = 100;

/** The server is asked whether it has this file. */
const isInDoubt = ({ upload, missing }: Entry) => upload.step === 'interrupted' && missing !== undefined;
/** A new task can belong to this file. */
const isLost = (entry: Entry) => entry.upload.step === 'unknown' || isInDoubt(entry);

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

  /** Whether the answer of the server can say how something in the list goes on. */
  hasOpenTasks(): boolean {
    return this.entries.some(
      (entry) => ['waiting', 'working'].includes(entry.upload.step) || isInDoubt(entry),
    );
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

  /** The user has a session again. A file that the server perhaps has waits for `ask`. */
  resume(): void {
    for (const entry of this.entries) {
      if (entry.upload.step === 'interrupted' && !isInDoubt(entry)) {
        this.change(entry, { step: 'queued', sent: 0 });
      }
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
    // The answer says nothing about files whose connection breaks after the question.
    const inDoubt = this.entries.filter(isInDoubt);
    // Without the tasks, or without knowing which of them are new, only the user can find out.
    if (!this.maySeeTasks() || this.newestTask === undefined) {
      for (const entry of inDoubt) this.change(entry, { step: 'unknown', canRepeat: true });
      this.sendNext();
    }
    if (!this.maySeeTasks()) return;
    const open = this.entries.filter(({ taskId, upload }) => taskId && !isFinished(upload));
    const count = tasksAtOnce + open.length;
    const tasks = await this.server.readTasks(count);
    const known = new Map(this.entries.flatMap((entry) => (entry.taskId ? [[entry.taskId, entry]] : [])));
    const before = this.newestTask;
    // The server can have a file whose answer is still on its way here. The next question finds the task again.
    const lost = new Set(this.entries.filter(isLost).map(({ upload }) => upload.name));
    const expected = new Set(
      this.entries
        .filter(({ upload }) => upload.step === 'sending' && (upload.sent === 1 || lost.has(upload.name)))
        .map(({ upload }) => upload.name),
    );
    const isEarly = (task: Task) => !known.has(task.task_id) && expected.has(task.input_data.filename ?? '');
    const early = tasks.filter((task) => task.id > (before ?? 0) && isEarly(task)).map(({ id }) => id);
    this.newestTask = Math.min(
      Math.max(before ?? 0, ...tasks.map(({ id }) => id)),
      ...early.map((id) => id - 1),
    );
    // The next question can fail, and these tasks are not new for a second time. So all of them get their
    // entry now. The oldest first, so that the newest ends at the top.
    for (const task of tasks.toReversed()) {
      // At the start, only an import that is not at its end is news.
      const isNews = before === undefined ? isUnfinishedTask(task) : task.id > before;
      if (isNews && !known.has(task.task_id) && !isEarly(task)) known.set(task.task_id, this.arrive(task));
    }
    // With very many new tasks, the ones of the lost files can be missing in the answer.
    const isComplete = tasks.length < count || tasks.some(({ id }) => id <= (before ?? 0));
    for (const entry of inDoubt) {
      if (!isInDoubt(entry)) continue;
      if (!isComplete) this.change(entry, { step: 'unknown', canRepeat: true });
      // While another file with this name is on its way, a new task can belong to both of them.
      else if (!expected.has(entry.upload.name)) this.miss(entry);
    }
    this.sendNext();
    for (const task of tasks.toReversed()) {
      const entry = known.get(task.task_id);
      if (entry) await this.follow(entry, task);
    }
    const listed = new Set(tasks.map(({ task_id }) => task_id));
    for (const entry of open) {
      if (!entry.taskId || listed.has(entry.taskId)) continue;
      const task = await this.server.readTask(entry.taskId);
      if (task) await this.follow(entry, task);
    }
  }

  /** The server has answered without a task for this file. */
  private miss(entry: Entry): void {
    entry.missing = (entry.missing ?? 0) + 1;
    if (entry.missing < answersWithoutTask) return;
    entry.missing = undefined;
    if (entry.attempts < automaticAttempts) this.change(entry, { step: 'queued', sent: 0 });
    else this.finish(entry, 'failed', { kind: 'refused', reason: 'lost' }, true);
  }

  /** A task that this tab does not know. */
  private arrive(task: Task): Entry {
    const name = task.input_data.filename ?? task.task_id;
    // The answer to an own upload got lost, and this is the file.
    const [lost, ...others] = this.entries.filter((entry) => isLost(entry) && entry.upload.name === name);
    const isClear = lost && others.length === 0;
    const entry = isClear ? lost : this.entry(name, 'waiting', {});
    entry.taskId = task.task_id;
    if (isClear) {
      this.change(entry, { step: 'waiting', canRepeat: false });
    } else {
      // Of several files with one name, only the user can say which one has arrived.
      for (const one of lost ? [lost, ...others] : []) this.change(one, { step: 'unknown', canRepeat: true });
      for (const one of this.entries) {
        if (one.upload.step === 'sending' && one.upload.name === name) one.hasNamesake = true;
      }
      this.put([entry, ...this.entries]);
    }
    return entry;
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
    // The server is away, or was a moment ago. Fewer files are in doubt when the others wait.
    if (this.entries.some(isInDoubt)) return;
    const active = this.entries.filter(({ upload }) => upload.step === 'sending').length;
    // The files at the end of the list came first.
    const next = this.entries.filter(({ upload }) => upload.step === 'queued').toReversed();
    for (const entry of next.slice(0, Math.max(0, transfers - active))) void this.send(entry);
  }

  private async send(entry: Entry): Promise<void> {
    const { file } = entry;
    if (!file) return;
    entry.hasNamesake = false;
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
      const taskId = await this.server.send(file, (part) => this.change(entry, { sent: part }));
      entry.taskId = taskId;
      // The task was in the list before this answer came, and looked like one of another program.
      this.put(this.entries.filter((other) => other === entry || other.taskId !== taskId));
      if (this.maySeeTasks()) this.change(entry, { step: 'waiting', sent: 1 });
      else this.finish(entry, 'handed-over');
    } catch (error) {
      this.stop(entry, error);
    }
    this.sendNext();
  }

  private stop(entry: Entry, error: unknown): void {
    const kind = error instanceof RequestError ? error.kind : 'broken';
    const canHaveArrived = entry.upload.sent === 1 || entry.hasNamesake;
    if (kind === 'signed-out') {
      entry.attempts = 0;
      this.change(entry, { step: 'interrupted' });
    } else if (kind === 'away' && canHaveArrived) {
      // The server can have the file. Sending it again could make a second document.
      this.change(entry, { step: 'unknown', canRepeat: true });
    } else if (kind === 'away') {
      // Also here: the browser does not always know that the last byte has left.
      entry.missing = 0;
      this.change(entry, { step: 'interrupted' });
    } else {
      const canRepeat = kind !== 'refused' && kind !== 'forbidden';
      this.finish(entry, 'failed', refusalOf(error), canRepeat);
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

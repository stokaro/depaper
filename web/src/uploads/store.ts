import type { Document } from '../api/client.ts';
import { RequestError } from '../api/failure.ts';
import { mostNamed } from './exceptions.ts';
import { isIncomplete, type Outcome, outcomeOf, refusalOf } from './outcome.ts';
import { type Progress, reasonOf } from './progress.ts';
import type { Task } from './task.ts';

export type Step =
  /** Other files are sent first. */
  | 'queued'
  | 'sending'
  /** The connection was lost or the session ended. It goes on by itself. */
  | 'interrupted'
  /** The server has the file and works on other ones first. */
  | 'waiting'
  | 'working'
  /** The user may not see tasks, so nobody can say how it went on. */
  | 'handed-over'
  | 'done'
  | 'failed';

export interface VersionTarget {
  document: number;
  label: string;
}

export interface Upload {
  readonly version?: VersionTarget | undefined;
  readonly id: number;
  readonly name: string;
  readonly step: Step;
  /** How much of the file has left this browser, from 0 to 1. */
  readonly sent: number;
  /** The last message about the work of the server. It is missing without the live connection. */
  readonly progress?: Progress | undefined;
  readonly outcome?: Outcome;
  /** Whether the user can send the same file again from here. */
  readonly canRepeat: boolean;
}

/** Nothing more happens by itself, or nobody can say what. The user can remove it from the list. */
export const isFinished = ({ step }: Upload): boolean => ['handed-over', 'done', 'failed'].includes(step);

/** What the store needs from the outside. */
export interface UploadServer {
  /**
   * Sends one file and returns the ID of the task. The server adds a file with
   * the same key only once. `onSent` tells how much has left the browser. A
   * failure is a RequestError.
   */
  send: (file: File, key: string, onSent: (part: number) => void, version?: VersionTarget) => Promise<string>;
  /** The newest imports of this user, the newest first. */
  readTasks: (count: number) => Promise<Task[]>;
  readTask: (taskId: string) => Promise<Task | undefined>;
  /** Specific older uploads over the live connection. */
  lookUp: (ids: string[]) => Promise<Task[]>;
  /** Includes only documents the user may see. */
  readDocuments: (ids: readonly number[]) => Promise<ReadonlyMap<number, Document>>;
}

interface Entry {
  upload: Upload;
  onAdded?: (() => void) | undefined;
  /** It is missing for a document that arrived in another way. */
  file?: File;
  /** Every attempt to send the file has this key. */
  key: string;
  taskId?: string;
  attempts: number;
  /** The last question came before the ID of the task, so its answer said nothing about this file. */
  isUnsure?: boolean;
}

/** Files at the same time. More of them would not be faster, and the page needs connections too. */
const transfers = 3;
/** A file that is lost twice will be lost again. The user decides then. */
const automaticAttempts = 2;
/** Imports in one answer. */
const tasksAtOnce = 50;

/** Milliseconds between two messages to the page. A thousand files change thousands of times. */
const pause = 100;

/** Another file gets another one. `randomUUID` would need HTTPS, and many archives at home do not have it. */
const newKey = () =>
  Array.from(crypto.getRandomValues(new Uint8Array(16)), (byte) => byte.toString(16).padStart(2, '0')).join(
    '',
  );

/** The server can have a task for this file, and its answer is not here yet. */
const isUnanswered = ({ upload: { step, sent }, attempts }: Entry) =>
  step === 'interrupted' ||
  (step === 'queued' && attempts > 0) ||
  (step === 'sending' && (sent === 1 || attempts > 1));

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
  /** The tasks that had an entry. One that the user has removed does not come back. */
  private readonly seen = new Set<string>();
  /** The newest message about each task, as long as only the list of the tasks can say more. */
  private readonly heard = new Map<string, Progress>();
  /** While connected the panel gets the tasks with the messages. Keep an
   * early answer until the request that sent its file has an ID too. */
  private firstBatch = false;
  private denied = false;
  private incoming: Map<string, Task> | undefined;
  private readonly listeners = new Set<() => void>();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private hasNews = false;
  private readonly server: UploadServer;
  private readonly onFinished: (upload: Upload, error?: unknown) => void;
  private readonly maySeeTasks: () => boolean;

  constructor(
    server: UploadServer,
    onFinished: (upload: Upload, error?: unknown) => void,
    maySeeTasks: () => boolean,
  ) {
    this.server = server;
    this.onFinished = onFinished;
    this.maySeeTasks = () => !this.denied && maySeeTasks();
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
    return this.entries.some(({ upload: { step } }) => step === 'waiting' || step === 'working');
  }

  connected(isOpen: boolean): void {
    this.denied = false;
    this.firstBatch = isOpen;
    this.incoming = isOpen ? new Map() : undefined;
  }

  receive(tasks: readonly Task[] | null): void {
    this.denied = tasks === null;
    if (!tasks || !this.maySeeTasks()) {
      // A lookup that started before the refusal may still be in flight.
      this.incoming = new Map();
      this.heard.clear();
      for (const entry of this.entries) {
        if (entry.taskId && !isFinished(entry.upload)) this.finish(entry, 'handed-over');
      }
      return;
    }
    for (const task of tasks) this.incoming?.set(task.task_id, task);
  }

  /** Whether a message of the live connection needs the list of the tasks. */
  hasQuestion(): boolean {
    if (!this.maySeeTasks()) return false;
    if (this.entries.some(({ taskId, isUnsure, upload }) => taskId && isUnsure && !isFinished(upload)))
      return true;
    const isClear = !this.entries.some(isUnanswered);
    if (this.incoming) {
      return [...this.incoming.keys()].some(
        (task) => isClear || this.entries.some(({ taskId }) => taskId === task),
      );
    }
    return [...this.heard.keys()].some(
      (task) => isClear || this.entries.some(({ taskId }) => taskId === task),
    );
  }

  add(files: readonly File[], version?: VersionTarget, onAdded?: () => void): void {
    const added = files.map((file) => this.entry(file.name, 'queued', { file, onAdded }, version));
    this.put([...added.reverse(), ...this.entries]);
    this.sendNext();
  }

  /** Sends a file again that has failed. */
  repeat(id: number): void {
    const entry = this.entries.find(({ upload }) => upload.id === id);
    if (!entry?.file || !entry.upload.canRepeat) return;
    entry.attempts = 0;
    const { name, version } = entry.upload;
    entry.upload = { id, name, version, step: 'queued', sent: 0, canRepeat: false };
    if (version) this.put([entry, ...this.entries.filter((one) => one !== entry)]);
    this.sendNext();
  }

  /** The server is there again, or the user has a session again. */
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

  /** The live connection tells about an import of this user. */
  hear(progress: Progress): void {
    const { taskId } = progress;
    const entry = this.entries.find((one) => one.taskId === taskId);
    if (!this.maySeeTasks() || (entry ? isFinished(entry.upload) : this.seen.has(taskId))) return;
    // The message does not have the name of the new document, or whose file this is.
    if (!entry || progress.isEnd) this.heard.set(taskId, progress);
    if (entry) this.change(entry, { step: 'working', progress });
  }

  /** Asks the server how the imports go on. One question is enough for many files. */
  async ask(): Promise<void> {
    if (!this.maySeeTasks()) return;
    const heard = [...this.heard];
    const open = this.entries.filter(({ taskId, upload }) => taskId && !isFinished(upload));
    // Messages about these files can be lost, for example when the live connection was closed.
    for (const entry of this.entries) {
      if (!entry.taskId && (isUnanswered(entry) || entry.upload.step === 'sending')) entry.isUnsure = true;
    }
    const incoming = this.incoming;
    const batch = incoming ? [...incoming.values()] : await this.server.readTasks(tasksAtOnce + open.length);
    if (this.incoming !== incoming) return;
    const tasks = await this.withReplacements(batch, open, incoming !== undefined);
    if (this.incoming !== incoming) return;
    for (const entry of open) entry.isUnsure = false;
    const known = new Map(this.entries.flatMap((entry) => (entry.taskId ? [[entry.taskId, entry]] : [])));
    const before = this.newestTask;
    // A task that nobody knows can belong to such a file. It stays new until the answer says so.
    const isClear = !this.entries.some(isUnanswered);
    // The next question can fail, and these tasks are not new for a second time. So all of them get their
    // entry now. The oldest first, so that the newest ends at the top.
    for (const task of tasks.toReversed()) {
      // At the start, only an import that is not at its end is news.
      const isNews =
        this.heard.has(task.task_id) || (before === undefined ? isUnfinishedTask(task) : task.id > before);
      let entry = known.get(task.task_id);
      if (!entry && isNews && isClear && !this.seen.has(task.task_id)) entry = this.arrive(task);
      if (!entry) continue;
      this.moveOn(entry, task);
      known.set(entry.taskId ?? task.task_id, entry);
    }
    if (isClear) this.newestTask = Math.max(before ?? 0, ...tasks.map(({ id }) => id));
    const updates = tasks.toReversed().flatMap((task) => {
      const entry = known.get(task.task_id);
      return entry ? [{ entry, task }] : [];
    });
    const listed = new Set(tasks.map(({ task_id }) => task_id));
    const ids = new Set<number>();
    for (const { entry, task } of updates) {
      if (entry.taskId !== task.task_id || isFinished(entry.upload) || isUnfinishedTask(task)) continue;
      const { document_id, duplicate_of, duplicate_in_trash, originals_kept } = task.result_data;
      if (document_id) ids.add(document_id);
      if (duplicate_of && !duplicate_in_trash) ids.add(duplicate_of);
      for (const { id } of originals_kept?.slice(0, mostNamed) ?? []) ids.add(id);
    }
    const documents = ids.size ? await this.server.readDocuments([...ids]) : new Map<number, Document>();
    for (const { entry, task } of updates) await this.follow(entry, task, documents);
    if (incoming && incoming === this.incoming) {
      this.firstBatch = false;
      for (const task of batch) {
        if ((isClear || known.has(task.task_id)) && incoming.get(task.task_id) === task)
          incoming.delete(task.task_id);
      }
    }
    // A message about a file that has no answer yet waits for the answer.
    for (const [taskId, progress] of heard) {
      const isKnown = isClear || this.seen.has(taskId);
      if (isKnown && (!incoming || listed.has(taskId)) && this.heard.get(taskId) === progress)
        this.heard.delete(taskId);
    }
  }

  /** Resolve retries before adding any rows. A replacement has a new ID but
   * only the previous attempt names it. A buffered "started" message can
   * already be stale when the next attempt arrives in the same batch. */
  private async withReplacements(batch: Task[], open: Entry[], live: boolean): Promise<Task[]> {
    const byId = new Map(batch.map((task) => [task.task_id, task]));
    const hasNew = batch.some((task) => !this.seen.has(task.task_id));
    const missing = new Set<string>();
    const follow = ({ result_data: { next_task_id: next } }: Task) => {
      if (!next) return;
      const replacement = byId.get(next);
      if (!replacement || (live && isUnfinishedTask(replacement))) missing.add(next);
    };
    for (const { taskId, isUnsure } of open) {
      if (!taskId) continue;
      const task = byId.get(taskId);
      if (
        live
          ? (this.firstBatch || hasNew || isUnsure) && (!task || (hasNew && isUnfinishedTask(task)))
          : !task
      )
        missing.add(taskId);
    }
    for (const task of batch) follow(task);
    const asked = new Set<string>();
    while (missing.size && live === !!this.incoming && this.maySeeTasks()) {
      const ids = [...missing].slice(0, live ? tasksAtOnce : 1);
      for (const id of ids) {
        asked.add(id);
        missing.delete(id);
      }
      const first = ids[0];
      if (!first) break;
      const more = live ? await this.server.lookUp(ids) : [await this.server.readTask(first)];
      for (const task of more) {
        if (!task) continue;
        byId.set(task.task_id, task);
        follow(task);
      }
      for (const id of missing) if (asked.has(id)) missing.delete(id);
    }
    return [...byId.values()].sort((a, b) => b.id - a.id);
  }

  /** A task that this tab does not know. */
  private arrive(task: Task): Entry {
    const entry = this.entry(task.input_data.filename ?? task.task_id, 'waiting', {});
    this.setTask(entry, task.task_id);
    const progress = this.heard.get(task.task_id);
    if (progress) entry.upload = { ...entry.upload, step: 'working', progress };
    this.put([entry, ...this.entries]);
    return entry;
  }

  private setTask(entry: Entry, taskId: string): void {
    entry.taskId = taskId;
    this.seen.add(taskId);
  }

  /** After a restart of the server in the middle of an import, another task does the same work again. */
  private moveOn(entry: Entry, { task_id, result_data: { next_task_id } }: Task): void {
    if (entry.taskId !== task_id || !next_task_id) return;
    this.setTask(entry, next_task_id);
    this.change(entry, { step: 'waiting', progress: this.heard.get(next_task_id) });
  }

  private async follow(entry: Entry, task: Task, documents: ReadonlyMap<number, Document>): Promise<void> {
    this.moveOn(entry, task);
    if (entry.taskId !== task.task_id || isFinished(entry.upload)) return;
    if (isUnfinishedTask(task)) {
      // A message can be newer than this answer.
      const step = task.status === 'started' || entry.upload.progress ? 'working' : 'waiting';
      if (entry.upload.step !== step) this.change(entry, { step, canRepeat: false });
      return;
    }
    const code = (this.heard.get(task.task_id) ?? entry.upload.progress)?.code ?? '';
    const outcome = await outcomeOf(task, async (id) => documents.get(id), reasonOf(code));
    if (!isFinished(entry.upload))
      this.finish(entry, outcome.kind === 'refused' ? 'failed' : 'done', outcome);
  }

  private sendNext(): void {
    // The server is away, or the session has ended.
    if (this.entries.some(({ upload }) => upload.step === 'interrupted')) return;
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
      const taskId = await this.server.send(
        file,
        entry.key,
        (part) => this.change(entry, { sent: part }),
        entry.upload.version,
      );
      this.accept(entry, taskId);
    } catch (error) {
      this.stop(entry, error);
    }
    this.sendNext();
  }

  private accept(entry: Entry, taskId: string): void {
    // The task can be in the list already, because it looked like one of another program.
    const other = this.entries.find((one) => one.taskId === taskId);
    this.setTask(entry, taskId);
    const progress = this.heard.get(taskId);
    if (other) {
      const { step, outcome } = other.upload;
      this.put(this.entries.filter((one) => one !== other));
      this.change(entry, {
        step,
        sent: 1,
        progress: progress ?? other.upload.progress,
        ...(outcome && { outcome }),
      });
      if (isFinished(entry.upload)) delete entry.file;
    } else if (this.maySeeTasks()) {
      this.change(entry, { step: progress ? 'working' : 'waiting', sent: 1, progress });
    } else {
      this.finish(entry, 'handed-over');
    }
  }

  private stop(entry: Entry, error: unknown): void {
    const kind = error instanceof RequestError ? error.kind : 'broken';
    if (kind === 'signed-out') {
      entry.attempts = 0;
      this.change(entry, { step: 'interrupted' });
    } else if (kind === 'away' && entry.attempts < automaticAttempts) {
      this.change(entry, { step: 'interrupted' });
    } else if (kind === 'away') {
      this.finish(entry, 'failed', { kind: 'refused', reason: 'lost' }, true, error);
    } else if (isIncomplete(error) && entry.attempts < automaticAttempts) {
      this.change(entry, { step: 'queued', sent: 0 });
    } else {
      const canRepeat = isIncomplete(error) || (kind !== 'refused' && kind !== 'forbidden');
      this.finish(entry, 'failed', refusalOf(error), canRepeat, error);
    }
  }

  private finish(entry: Entry, step: Step, outcome?: Outcome, canRepeat = false, error?: unknown): void {
    this.change(entry, { step, canRepeat: canRepeat && !!entry.file, ...(outcome && { outcome }) });
    // The browser may forget a large file now.
    if (!canRepeat) delete entry.file;
    this.onFinished(entry.upload, error);
  }

  private entry(
    name: string,
    step: Step,
    rest: Pick<Entry, 'file' | 'onAdded'>,
    version?: VersionTarget,
  ): Entry {
    this.lastId += 1;
    return {
      ...rest,
      key: newKey(),
      attempts: 0,
      upload: { id: this.lastId, name, version, step, sent: rest.file ? 0 : 1, canRepeat: false },
    };
  }

  private change(entry: Entry, changes: Partial<Upload>): void {
    entry.upload = { ...entry.upload, ...changes };
    this.put(this.entries);
    // The task can finish before the reply. A user who cannot read tasks
    // follows the document itself as soon as the server takes the file.
    if (changes.step === 'done' || changes.step === 'handed-over') {
      entry.onAdded?.();
      delete entry.onAdded;
    }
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

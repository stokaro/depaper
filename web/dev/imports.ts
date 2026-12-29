import { createHash, randomUUID } from 'node:crypto';
import type { components } from '../src/api/schema.ts';
import { completeDocument } from './archive.ts';

type Document = components['schemas']['Document'];
type Task = components['schemas']['Task'];

/** Milliseconds after the upload. */
const startsAfter = 300;
const endsAfter = 1200;

/** The messages about an import. The rest of the time belongs to the end. */
const steps = [
  { after: startsAfter, message: 'new_file', status: 'STARTED', current_progress: 0 },
  { after: startsAfter + 50, message: 'parsing_document', status: 'WORKING', current_progress: 20 },
  { after: startsAfter + 500, message: 'generating_thumbnail', status: 'WORKING', current_progress: 70 },
  { after: startsAfter + 650, message: 'parse_date', status: 'WORKING', current_progress: 90 },
  { after: startsAfter + 750, message: 'save_document', status: 'WORKING', current_progress: 95 },
];

/** The name of a file decides what happens with it. */
const isRefused = (name: string) => name.endsWith('.bin');
const isDamaged = (name: string) => name.startsWith('damaged');
/** The server restarts in the middle, and another task does the work again. */
const isInterrupted = (name: string) => name.startsWith('interrupted');
/** The serial number is taken. The live connection has a name for this reason. */
const isTaken = (name: string) => name.includes('taken');
/** Everything takes longer, so that a test can look at each step. */
const slowness = (name: string) => (name.startsWith('slow') ? 5 : 1);

const titleOf = (name: string) => name.replace(/\.[^.]*$/, '');

export type Imports = ReturnType<typeof createImports>;

/**
 * Takes files and works on them like the server. The new documents are available
 * by ID and ordinary lists retain the counts expected by their fixtures.
 */
export function createImports() {
  const tasks: {
    task: Task;
    name: string;
    time: number;
    document: Document;
    next?: string;
    /** For a file that the server has made. Undefined until the import is done. */
    made?: { result: object | undefined };
  }[] = [];
  /** The task and the content of each key of a user. */
  const keys = new Map<string, { task: string; hash: string }>();
  const contents = new Map<string, Document['duplicate_documents'][number]>();
  const listeners = new Set<{
    owner: number;
    send: (message: object) => void;
    update: (id?: string, end?: boolean) => void;
  }>();

  /** Tells the pages of the owner how the import goes on, at the times that `now` has too. */
  const report = ({ task: { task_id, owner }, name, document, next }: (typeof tasks)[number], wait = 0) => {
    const tell = (after: number, change: object) =>
      setTimeout(
        () => {
          const data = {
            filename: name,
            task_id,
            max_progress: 100,
            document_id: null,
            owner_id: owner,
            users_can_view: [],
            groups_can_view: [],
            ...change,
          };
          for (const one of listeners) {
            if (one.owner !== owner) continue;
            one.send({ type: 'status_update', data });
            if (after === startsAfter) one.update(task_id);
            if (after === endsAfter) one.update(task_id, true);
          }
        },
        wait + after * slowness(name),
      );
    for (const { after, ...step } of steps) tell(after, step);
    // The task that does the work again tells about the end.
    if (next) return;
    const isBad = isDamaged(name) || isTaken(name);
    const failure = { message: isTaken(name) ? 'asn_already_exists' : 'failed', status: 'FAILED' };
    const success = { message: 'finished', status: 'SUCCESS', document_id: document.id };
    tell(endsAfter, { current_progress: 100, ...(isBad ? failure : success) });
  };

  const taskOf = (name: string, owner: number) => ({
    id: tasks.length + 1,
    task_id: randomUUID() as string,
    task_type: 'consume_file' as const,
    task_type_display: 'Import',
    trigger_source: 'web_ui' as const,
    trigger_source_display: 'Web interface',
    status: 'pending' as const,
    status_display: 'Waiting',
    date_created: new Date().toISOString(),
    date_started: null,
    date_done: null,
    duration_seconds: null,
    wait_time_seconds: null,
    input_data: { filename: name },
    result_data: null,
    related_document_ids: [],
    acknowledged: false,
    owner,
  });

  const now = (
    { task, name, time, document, next, made }: (typeof tasks)[number],
    finished?: string,
  ): Task => {
    const age = task.task_id === finished ? endsAfter : (Date.now() - time) / slowness(name);
    if (age < startsAfter) return task;
    if (age < endsAfter || (made && !made.result)) return { ...task, status: 'started' };
    if (next) {
      const error_message = `${name}: the server was stopped. The import starts again.`;
      return { ...task, status: 'failure', result_data: { error_message, next_task_id: next } };
    }
    if (!isDamaged(name) && !isTaken(name)) {
      return { ...task, status: 'success', result_data: { document_id: document.id, ...made?.result } };
    }
    const error_message = `${name}: ${isTaken(name) ? 'the number is taken' : 'the file is damaged'}`;
    return { ...task, status: 'failure', result_data: { error_message } };
  };

  return {
    async receive(
      form: FormData,
      owner: number,
      key: string | null,
      version?: { document: Document; save: () => void },
    ): Promise<Response> {
      const file = form.get('document');
      if (!(file instanceof File)) return Response.json({ document: ['No file was sent.'] }, { status: 400 });
      if (isRefused(file.name)) {
        return Response.json({ document: ['This type of file cannot be imported.'] }, { status: 400 });
      }
      const size = form.get('file_size');
      if (size !== null && size !== String(file.size)) {
        return Response.json({ file_size: ['The file has another size.'] }, { status: 400 });
      }
      if (file.size === 0) {
        return Response.json({ document: ['The file is empty.'] }, { status: 400 });
      }
      const hash = createHash('sha256')
        .update(String(version?.document.id ?? 'new'))
        .update(Buffer.from(await file.arrayBuffer()))
        .digest('hex');
      const keyOfUser = key && `${owner} ${key}`;
      const known = keyOfUser && keys.get(keyOfUser);
      if (known) {
        const isSame = known.hash === hash;
        const answer = isSame ? known.task : { detail: 'This user has sent another file with this key.' };
        return Response.json(answer, { status: isSame ? 200 : 422 });
      }
      if (version) {
        const task = this.take(file.name, owner, version.document, () => {
          if (!isDamaged(file.name) && !isTaken(file.name)) version.save();
          return {};
        });
        if (keyOfUser) keys.set(keyOfUser, { task, hash });
        return Response.json(task);
      }
      const copy = contents.get(hash);
      const id = 20_001 + tasks.length;
      contents.set(hash, { id, title: titleOf(file.name), deleted_at: null });
      const task_id = randomUUID();
      if (keyOfUser) keys.set(keyOfUser, { task: task_id, hash });
      const next = isInterrupted(file.name) ? randomUUID() : undefined;
      const first = {
        name: file.name,
        time: Date.now(),
        task: { ...taskOf(file.name, owner), task_id },
        document: completeDocument({
          id,
          title: titleOf(file.name),
          created: '2026-10-12',
          original_file_name: file.name,
          mime_type: file.type,
          duplicate_documents: copy ? [copy] : [],
        }),
      };
      const attempt = { ...first, ...(next && { next }) };
      tasks.push(attempt);
      report(attempt);
      if (next) {
        const task = { ...first.task, id: tasks.length + 1, task_id: next };
        const again = { ...first, time: first.time + endsAfter, task };
        tasks.push(again);
        report(again, endsAfter);
      }
      return Response.json(task_id);
    },

    /** A file that the server has made of stored ones. `store` puts it into the archive, and returns the result. */
    take(name: string, owner: number, document: Document, store: () => object): string {
      const made: { result: object | undefined } = { result: undefined };
      const one = { name, time: Date.now(), task: taskOf(name, owner), document, made };
      tasks.push(one);
      // This timer runs before the one of the message about the end.
      setTimeout(() => {
        made.result = store();
      }, endsAfter * slowness(name));
      report(one);
      return one.task.task_id;
    },

    /** Sends the messages about the imports of this user, until somebody calls the result. */
    listen(owner: number, send: (message: object) => void, panel: boolean, mayRead: boolean): () => void {
      const update = (idOfTask?: string, end = false) => {
        if (!panel) return;
        const data = mayRead
          ? tasks
              .filter(
                ({ task, time }) =>
                  task.owner === owner && (idOfTask ? task.task_id === idOfTask : time <= Date.now()),
              )
              .slice(-50)
              .reverse()
              .map((one) => {
                const { id, task_id, status, input_data, result_data } = now(one, end ? idOfTask : undefined);
                return { id, task_id, status, input_data, result_data };
              })
          : null;
        send({ type: 'import_tasks', data });
      };
      update();
      const listener = { owner, send, update };
      listeners.add(listener);
      return () => listeners.delete(listener);
    },

    tasks(filters: URLSearchParams): Task[] {
      const id = filters.get('task_id');
      const wanted = filters.get('owner');
      return tasks
        .filter(({ task, time }) => time <= Date.now() && (id === null || task.task_id === id))
        .filter((one) => wanted === null || String(one.task.owner) === wanted)
        .map((one) => now(one))
        .reverse();
    },

    document: (id: number): Document | undefined =>
      tasks.find(({ document }) => document.id === id)?.document,
  };
}

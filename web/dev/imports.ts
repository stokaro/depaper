import { createHash, randomUUID } from 'node:crypto';
import type { components } from '../src/api/schema.ts';
import { completeDocument } from './archive.ts';

type Document = components['schemas']['Document'];
type Task = components['schemas']['Task'];

/** Milliseconds after the upload. */
const startsAfter = 300;
const endsAfter = 1200;

/** The name of a file decides what happens with it. */
const isRefused = (name: string) => name.endsWith('.bin');
const isDamaged = (name: string) => name.startsWith('damaged');
/** The server restarts in the middle, and another task does the work again. */
const isInterrupted = (name: string) => name.startsWith('interrupted');

const titleOf = (name: string) => name.replace(/\.[^.]*$/, '');

/**
 * Takes files and works on them like the server. The new documents have an
 * address but are not in the list, because its tests count the documents.
 */
export function createImports() {
  const tasks: { task: Task; name: string; time: number; document: Document; next?: string }[] = [];
  /** The task and the content of each key of a user. */
  const keys = new Map<string, { task: string; hash: string }>();
  const contents = new Map<string, Document['duplicate_documents'][number]>();

  const now = ({ task, name, time, document, next }: (typeof tasks)[number]): Task => {
    const age = Date.now() - time;
    if (age < startsAfter) return task;
    if (age < endsAfter) return { ...task, status: 'started' };
    if (next) {
      const error_message = `${name}: the server was stopped. The import starts again.`;
      return { ...task, status: 'failure', result_data: { error_message, next_task_id: next } };
    }
    if (!isDamaged(name)) {
      return { ...task, status: 'success', result_data: { document_id: document.id } };
    }
    const error_message = `${name}: the file is damaged`;
    return { ...task, status: 'failure', result_data: { error_message } };
  };

  return {
    async receive(form: FormData, owner: number, key: string | null): Promise<Response> {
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
        .update(Buffer.from(await file.arrayBuffer()))
        .digest('hex');
      const keyOfUser = key && `${owner} ${key}`;
      const known = keyOfUser && keys.get(keyOfUser);
      if (known) {
        const isSame = known.hash === hash;
        const answer = isSame ? known.task : { detail: 'This user has sent another file with this key.' };
        return Response.json(answer, { status: isSame ? 200 : 422 });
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
        task: {
          id: tasks.length + 1,
          task_id,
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
          input_data: { filename: file.name },
          result_data: null,
          related_document_ids: [],
          acknowledged: false,
          owner,
        },
        document: completeDocument({
          id,
          title: titleOf(file.name),
          created: '2026-10-12',
          original_file_name: file.name,
          mime_type: file.type,
          duplicate_documents: copy ? [copy] : [],
        }),
      };
      tasks.push({ ...first, ...(next && { next }) });
      if (next) {
        const task = { ...first.task, id: tasks.length + 1, task_id: next };
        tasks.push({ ...first, time: first.time + endsAfter, task });
      }
      return Response.json(task_id);
    },

    tasks(filters: URLSearchParams): Task[] {
      const id = filters.get('task_id');
      const wanted = filters.get('owner');
      return tasks
        .filter(({ task, time }) => time <= Date.now() && (id === null || task.task_id === id))
        .filter((one) => wanted === null || String(one.task.owner) === wanted)
        .map(now)
        .reverse();
    },

    document: (id: number): Document | undefined =>
      tasks.find(({ document }) => document.id === id)?.document,
  };
}

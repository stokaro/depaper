/** The background tasks of the synthetic archive, beside the ones that a test starts itself. */

import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';

type Task = components['schemas']['Task'];
type Known = Partial<Task>;

const minute = 60_000;

/** Everybody can find this one by its number only, because somebody has dismissed it. */
export const dismissedTask = '3f2b8c1e-0000-4000-8000-000000000001';

const words: Partial<Record<Task['task_type'], string>> = {
  consume_file: 'Consume File',
  mail_fetch: 'Mail Fetch',
  bulk_update: 'Bulk Update',
  sanity_check: 'Sanity Check',
  train_classifier: 'Train Classifier',
};

type Ended = Pick<Task, 'status'> & Partial<Task>;

/** The newest one comes first, and each one is seven minutes older. */
function sampleTasks(archive: Archive): Task[] {
  const now = Date.now();
  const [first = 0, second = 0] = archive.documents.map(({ id }) => id);
  const file = (filename: string, rest: Ended): Partial<Task> => ({
    task_type: 'consume_file',
    trigger_source: 'folder_consume',
    input_data: { filename, mime_type: 'application/pdf' },
    ...rest,
  });
  const failure = (error_message: string, more: object = {}) => ({
    status: 'failure' as const,
    result_data: { error_type: 'File', error_message, ...more },
  });
  const present = 'The archive has this file already.';
  const rows: Partial<Task>[] = [
    file('Large scan.tiff', { status: 'started', trigger_source: 'web_ui' }),
    { task_type: 'train_classifier', trigger_source: 'scheduled', status: 'pending' },
    file('Contract of the house.docx', {
      status: 'success',
      related_document_ids: [first],
      result_data: {
        document_id: first,
        missing: ['The deleted text is left out.', '2 comments are only in the text, and not on the pages.'],
      },
    }),
    file('Bill of the garage.pdf', failure('Bill of the garage.pdf: The file is damaged. Send it again.')),
    file('Rent.pdf', {
      ...failure(`Rent.pdf: ${present}`, { duplicate_of: second, duplicate_in_trash: false }),
      related_document_ids: [second],
    }),
    file('Taxes.pdf', {
      ...failure(`Taxes.pdf: ${present} Its document was in the trash.`, {
        duplicate_of: second,
        duplicate_in_trash: true,
      }),
      related_document_ids: [second],
    }),
    {
      task_type: 'mail_fetch',
      trigger_source: 'scheduled',
      ...failure('The mail server refuses the password of the account “Office”. Enter it again.'),
    },
    {
      task_type: 'sanity_check',
      trigger_source: 'manual',
      status: 'revoked',
      result_data: { reason: 'The next time of this job came before it began.' },
    },
    {
      task_type: 'bulk_update',
      trigger_source: 'web_ui',
      status: 'success',
      input_data: { document_count: 12, operation: 'modify_tags' },
    },
    file('Old bill.pdf', { status: 'success', acknowledged: true, task_id: dismissedTask }),
    ...Array.from({ length: 30 }, (_, index) => {
      const { id = 0 } = archive.documents[index + 2] ?? {};
      const name = `Scan ${String(index + 1).padStart(2, '0')}.pdf`;
      return file(name, { status: 'success', related_document_ids: [id], result_data: { document_id: id } });
    }),
  ];
  return rows.map((row, index) => {
    const created = now - (index + 1) * 7 * minute;
    const { status = 'success', task_type = 'consume_file', trigger_source = 'system' } = row;
    const hasEnded = status !== 'pending' && status !== 'started';
    const at = (time: number) => new Date(time).toISOString();
    return {
      id: 9100 - index,
      task_id: `3f2b8c1e-0000-4000-9000-${String(index).padStart(12, '0')}`,
      task_type_display: words[task_type] ?? task_type,
      trigger_source_display: trigger_source,
      status_display: status,
      date_created: at(created),
      date_started: status === 'pending' ? null : at(created + 2000),
      date_done: hasEnded ? at(created + 5000) : null,
      duration_seconds: hasEnded ? 3 : null,
      wait_time_seconds: status === 'pending' ? null : 2,
      input_data: {},
      result_data: null,
      related_document_ids: [],
      acknowledged: false,
      owner: null,
      ...row,
      status,
      task_type,
      trigger_source,
    };
  });
}

const messageOf = ({ result_data: result }: Known) => String(result?.error_message ?? result?.reason ?? '');

/** Whether the server would find this task. One that a test has started does not have all fields. */
function passes(task: Known, query: URLSearchParams): boolean {
  const { status = '', task_type: type, date_created, date_done } = task;
  const isOneOf = (name: string, value: string | undefined) => {
    const wanted = query.getAll(name);
    return !wanted.length || value === undefined || wanted.includes(value);
  };
  const has = (name: string, text: string) =>
    text.toLowerCase().includes((query.get(name) ?? '').toLowerCase());
  const isOpen = status === 'pending' || status === 'started';
  const until = query.get('date_done_before');
  const after = query.get('date_created_after');
  return (
    isOneOf('status', status) &&
    isOneOf('task_type', type) &&
    isOneOf('trigger_source', task.trigger_source) &&
    isOneOf('task_id', task.task_id) &&
    (!query.has('parent_task_id') || task.input_data?.parent_task_id === query.get('parent_task_id')) &&
    isOneOf('owner', task.owner === undefined ? undefined : String(task.owner)) &&
    has('name', `${task.input_data?.filename ?? ''} ${words[type ?? 'consume_file'] ?? ''}`) &&
    has('result', messageOf(task)) &&
    (!query.has('acknowledged') || String(task.acknowledged ?? false) === query.get('acknowledged')) &&
    (!query.has('is_complete') || String(!isOpen) === query.get('is_complete')) &&
    (!until || (!isOpen && (!date_done || date_done <= until))) &&
    (!after || !date_created || date_created >= after)
  );
}

const countBy = (tasks: Known[], name: 'task_type' | 'trigger_source') => {
  const counts: Record<string, number> = {};
  for (const { [name]: value = 'other' } of tasks) counts[value] = (counts[value] ?? 0) + 1;
  return counts;
};

/** The files of the last two imports are the same. The archive that all tests share stays as it is. */
function addCopy({ documents }: Archive): void {
  const [older, newer] = documents.slice(30, 32);
  if (!older || !newer || documents.length > 1000) return;
  const copy = ({ id, title }: typeof older) => ({ id, title: title ?? '', deleted_at: null });
  older.duplicate_documents = [copy(newer)];
  newer.duplicate_documents = [copy(older)];
}

export function createTasks(archive: Archive) {
  const samples = sampleTasks(archive);
  addCopy(archive);
  const dismissed = new Set<number>();
  /** All tasks that pass, the newest one first. `started` are the ones of the tests. */
  const find = (query: URLSearchParams, started: Known[]): Known[] => {
    const all = [...started, ...samples].map((task) =>
      dismissed.has(task.id ?? 0) ? { ...task, acknowledged: true } : task,
    );
    const found = all.filter((task) => passes(task, query));
    const field = query.get('ordering') === '-date_done' ? 'date_done' : 'date_created';
    return found.sort((one, other) => (other[field] ?? '9').localeCompare(one[field] ?? '9'));
  };
  return {
    find,

    counts(query: URLSearchParams, started: Known[]): object {
      const without = new URLSearchParams(query);
      without.delete('status');
      const found = find(without, started);
      const count = (...wanted: string[]) =>
        found.filter(({ status = '' }) => wanted.includes(status)).length;
      return {
        all: found.length,
        needs_attention: count('failure', 'revoked'),
        in_progress: count('pending', 'started'),
        completed: count('success'),
        ...(query.get('with_choices') === 'true' && {
          task_types: countBy(found, 'task_type'),
          trigger_sources: countBy(found, 'trigger_source'),
        }),
      };
    },

    dismiss(
      { tasks, filters }: { tasks?: number[]; filters?: Record<string, unknown> },
      started: Known[],
    ): object {
      const query = new URLSearchParams();
      for (const [name, value] of Object.entries(filters ?? {}))
        for (const one of [value].flat()) query.append(name, String(one));
      const wanted =
        tasks ?? find(query, started).flatMap(({ id, acknowledged }) => (id && !acknowledged ? [id] : []));
      for (const id of wanted) dismissed.add(id);
      return { result: wanted.length };
    },
  };
}

import type { OlderCopy } from '../api/queries.ts';
import { taskFrom } from '../uploads/task.ts';
import type { Task } from './requests.ts';

/** What the page reads out of the open parts of a task. They depend on its type, and other versions write them. */
export interface TaskFacts {
  /** The file of an import. */
  file: string | undefined;
  /** The name of an operation on many documents, for example `modify_tags`. */
  operation: string | undefined;
  documents: number | undefined;
  /** Why it has failed, or why it was canceled. */
  message: string | undefined;
  /** What the document does not have from its file, one sentence for each part. */
  missing: readonly string[];
  /** The new document, or the one that the task is about. */
  document: { id: number; isNew: boolean } | undefined;
  /** The document that had the file before. The server has refused the file, or imported it once more. */
  older: OlderCopy | undefined;
}

const textOf = (value: unknown) => (typeof value === 'string' && value.trim() ? value : undefined);

export const isOver = ({ status }: Pick<Task, 'status'>): boolean =>
  status !== 'pending' && status !== 'started';

export const hasFailed = ({ status }: Pick<Task, 'status'>): boolean =>
  isOver({ status }) && status !== 'success';

/** Whether the user can dismiss it. The end of a task that still runs would be hidden too. */
export const canGo = (task: Pick<Task, 'status' | 'acknowledged'>): boolean =>
  isOver(task) && !task.acknowledged;

/** With the older document of an import, if there is one. A task knows it only when the file was refused. */
export function factsOf(task: Task, older?: OlderCopy): TaskFacts {
  const { input_data: input } = task;
  const {
    missing = [],
    error_message,
    reason,
    duplicate_of,
    duplicate_in_trash,
  } = taskFrom(task).result_data;
  const isImport = task.task_type === 'consume_file';
  const isRefused = duplicate_of !== undefined;
  // The server leaves out the number of a document that this user may not see.
  const [id] = task.related_document_ids;
  const { document_count: documents } = input;
  return {
    file: textOf(input.filename),
    operation: textOf(input.operation),
    documents: typeof documents === 'number' ? documents : undefined,
    message: textOf(error_message) ?? textOf(reason),
    missing,
    document: id === undefined || isRefused ? undefined : { id, isNew: isImport },
    older: isRefused
      ? { id: duplicate_of, isInTrash: duplicate_in_trash === true }
      : isImport
        ? older
        : undefined,
  };
}

/** The document that this import has made. */
export function newDocumentOf(task: Task): number | undefined {
  const { document } = factsOf(task);
  return document?.isNew ? document.id : undefined;
}

/**
 * A number for each entry that has the name of another one and was added in the same minute, for example because
 * somebody has uploaded a file twice. Without it, a screen reader could not tell them apart. The oldest one is the
 * first, so a new entry changes no other number.
 */
export function numbersOf(tasks: readonly Task[]): ReadonlyMap<number, number> {
  const same = new Map<string, number[]>();
  for (const task of tasks) {
    const { file, operation } = factsOf(task);
    const key = [task.date_created.slice(0, 16), task.task_type, operation, file].join('\n');
    same.set(key, [...(same.get(key) ?? []), task.id]);
  }
  const groups = [...same.values()].filter((ids) => ids.length > 1);
  return new Map(
    groups.flatMap((ids) =>
      ids.toSorted((one, other) => one - other).map((id, index): [number, number] => [id, index + 1]),
    ),
  );
}

/** The input or the result as a text with lines. Nothing for an empty one. */
export const formatted = (data: object | null): string | undefined =>
  data && Object.keys(data).length > 0 ? JSON.stringify(data, null, 2) : undefined;

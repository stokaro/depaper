import type { LiveMessage } from '../api/live.ts';
import type { Reason } from './outcome.ts';

/** What the server has told about an import through the live connection. */
export interface Progress {
  readonly taskId: string;
  /** The name of the step or of the end. The server can know more of them than this page. */
  readonly code: string;
  /** From 0 to 1. */
  readonly part: number;
  readonly isEnd: boolean;
}

interface Heard {
  /** Only the upload panel gets this flag. Ownership of the document can change. */
  ownImport: boolean | undefined;
  progress: Progress;
  /** Null for a file that belongs to nobody. */
  owner: number | null;
  /** Whether there is a new document. */
  hasDocument: boolean;
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null;

/** Undefined for a message about something else. */
export function progressFrom({ type, data }: LiveMessage): Heard | undefined {
  if (type !== 'status_update' || !isObject(data)) return undefined;
  const { task_id, message, status, current_progress, max_progress, owner_id, document_id } = data;
  return {
    ownImport: typeof data.own_import === 'boolean' ? data.own_import : undefined,
    progress: {
      taskId: String(task_id),
      code: String(message),
      part: Number(current_progress) / Number(max_progress),
      isEnd: status === 'SUCCESS' || status === 'FAILED',
    },
    owner: typeof owner_id === 'number' ? owner_id : null,
    hasDocument: status === 'SUCCESS' && document_id !== null,
  };
}

const reasons = new Map<string, Reason>([
  ['document_already_exists', 'duplicate'],
  ['document_already_exists_in_trash', 'duplicate-in-trash'],
  ['asn_already_exists', 'number-taken'],
  ['asn_already_exists_in_trash', 'number-in-trash'],
  ['asn_value_out_of_range', 'number-out-of-range'],
  ['unsupported_type', 'unsupported'],
  ['file_not_found', 'gone'],
  ['pre_consume_script_not_found', 'no-first-script'],
  ['pre_consume_script_error', 'first-script'],
  ['post_consume_script_not_found', 'no-last-script'],
  ['post_consume_script_error', 'last-script'],
]);

/** Undefined for a failure without a name of its own. The task has the words of the server then. */
export const reasonOf = (code: string): Reason | undefined => reasons.get(code);

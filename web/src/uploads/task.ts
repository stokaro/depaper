import type { components } from '../api/schema.ts';

/** A task of the server that imports a file, with the parts that the interface uses. */
export interface Task {
  id: number;
  /** The answer to the upload. */
  task_id: string;
  /** `pending`, `started`, `success`, `failure` or `revoked`. */
  status: string;
  input_data: { filename?: string | undefined };
  result_data: {
    document_id?: number | undefined;
    duplicate_of?: number | undefined;
    duplicate_in_trash?: boolean | undefined;
    error_message?: string | undefined;
    reason?: string | undefined;
    /** The server was interrupted, and this task does the work again. */
    next_task_id?: string | undefined;
  };
}

type Answer = Pick<components['schemas']['Task'], keyof Task>;

const text = (value: unknown) => (typeof value === 'string' ? value : undefined);
const number = (value: unknown) => (typeof value === 'number' ? value : undefined);

/** The description leaves the content of both objects open, because it depends on the type of the task. */
export function taskFrom({ id, task_id, status, input_data, result_data }: Answer): Task {
  const { document_id, duplicate_of, duplicate_in_trash, error_message, reason, next_task_id } =
    result_data ?? {};
  return {
    id,
    task_id,
    status,
    input_data: { filename: text(input_data.filename) },
    result_data: {
      document_id: number(document_id),
      duplicate_of: number(duplicate_of),
      duplicate_in_trash: duplicate_in_trash === true,
      error_message: text(error_message),
      reason: text(reason),
      next_task_id: text(next_task_id),
    },
  };
}

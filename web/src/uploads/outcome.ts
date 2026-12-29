import type { Document } from '../api/client.ts';
import { RequestError } from '../api/failure.ts';
import { mostNamed } from './exceptions.ts';
import type { Task } from './task.ts';

/** Why there is no new document. */
export type Reason =
  | 'duplicate'
  | 'duplicate-in-trash'
  /** The server has said why, in words. */
  | 'said'
  /** The serial number belongs to another document. */
  | 'number-taken'
  | 'number-in-trash'
  | 'number-out-of-range'
  | 'unsupported'
  /** The file was removed before the server could read it. */
  | 'gone'
  /** The programs of the administrator that run before and after an import. */
  | 'no-first-script'
  | 'first-script'
  | 'no-last-script'
  | 'last-script'
  | 'too-large'
  | 'forbidden'
  | 'lost'
  /** The browser has sent less than the file, or more. */
  | 'incomplete'
  /** The server had too much to do. */
  | 'busy'
  | 'unreadable'
  | 'broken';

export type Outcome =
  | {
      kind: 'imported';
      originalScan?: number;
      /** Undefined if the user may not see the document. */
      document?: { id: number; title: string } | undefined;
      /** Another document has the same content. */
      isCopy: boolean;
      /** For example that the file was split into several documents. */
      words?: string | undefined;
      /** What the document does not have from its file. */
      missing?: string[] | undefined;
      /** The old documents that are still there beside this joined one. */
      kept?: Kept | undefined;
    }
  | {
      kind: 'refused';
      originalScan?: number;
      reason: Reason;
      /** The reason in the words of the server, in English. */
      words?: string | undefined;
      /** The document that is there already, if the user may see it. */
      document?: { id: number; title: string } | undefined;
    };

export interface Kept {
  count: number;
  /** The first ones with their titles. A document that is gone has none. */
  named: readonly { id: number; title: string; reason: string }[];
}

type ReadDocument = (id: number) => Promise<Document | undefined>;

const short = (document: Document | undefined) =>
  document && { id: document.id, title: document.title ?? '' };

async function keptOf(task: Task, readDocument: ReadDocument): Promise<Kept | undefined> {
  const { originals_kept: kept } = task.result_data;
  if (!kept) return undefined;
  const named = kept.slice(0, mostNamed).map(async ({ id, reason }) => {
    const document = await readDocument(id);
    return { id, title: document?.title ?? '', reason };
  });
  return { count: kept.length, named: await Promise.all(named) };
}

/**
 * What came out of a finished task. The reason comes from the live connection
 * and has a text in the language of the user. The task has only words.
 */
export async function outcomeOf(
  task: Task,
  readDocument: ReadDocument,
  heard?: Reason | undefined,
): Promise<Outcome> {
  const { document_id, duplicate_of, duplicate_in_trash, error_message, reason, missing } = task.result_data;
  if (task.result_data.scan_original === true) {
    const originalScan = task.id;
    return task.status === 'success'
      ? { kind: 'imported', originalScan, isCopy: false, words: reason }
      : { kind: 'refused', originalScan, reason: 'said', words: error_message ?? reason };
  }
  if (task.status === 'success') {
    const document = document_id ? await readDocument(document_id) : undefined;
    const isCopy = !!document?.duplicate_documents?.length;
    const words = document_id ? undefined : reason;
    const kept = await keptOf(task, readDocument);
    return { kind: 'imported', document: short(document), isCopy, words, missing, ...(kept && { kept }) };
  }
  if (!duplicate_of && heard) return { kind: 'refused', reason: heard };
  if (!duplicate_of) return { kind: 'refused', reason: 'said', words: error_message ?? reason };
  return {
    kind: 'refused',
    reason: duplicate_in_trash ? 'duplicate-in-trash' : 'duplicate',
    document: duplicate_in_trash ? undefined : short(await readDocument(duplicate_of)),
  };
}

/** Whether the server got another number of bytes than the file has. It has forgotten them. */
export const isIncomplete = (error: unknown): boolean =>
  error instanceof RequestError && 'file_size' in error.reasons;

/** Why a file did not get to the server. */
export function refusalOf(error: unknown): Outcome {
  if (!(error instanceof RequestError)) return { kind: 'refused', reason: 'broken' };
  if (isIncomplete(error)) return { kind: 'refused', reason: 'incomplete' };
  if (error.status === 413) return { kind: 'refused', reason: 'too-large' };
  if (error.kind === 'forbidden') return { kind: 'refused', reason: 'forbidden' };
  if (error.kind === 'busy' && error.status === 503) return { kind: 'refused', reason: 'busy' };
  const words = Object.values(error.reasons).join(' ');
  return words ? { kind: 'refused', reason: 'said', words } : { kind: 'refused', reason: 'broken' };
}

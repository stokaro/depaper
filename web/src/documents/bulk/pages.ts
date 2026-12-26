/** Operations that make new PDF files of the selected documents: the choices, and what the server says at the end. */

import type { MessageId, Translate } from '../../text/catalog.ts';
import { type Exception, exceptionsFrom, mostNamed } from '../../uploads/exceptions.ts';

/** The server makes no more new files in one request. */
export const mostTurned = 10_000;

export type QuarterTurns = 90 | 180 | 270;

export type PageChange =
  | { kind: 'turn'; degrees: QuarterTurns }
  | {
      kind: 'join';
      /** The order of the pages. */
      order: readonly number[];
      /** The new document gets the fields of this one. */
      like: number | null;
      /** An original that is no PDF is there with its archive version. */
      takesArchive: boolean;
      /** The old documents go to the trash after the new one is there. */
      removesOld: boolean;
    };

/** Clockwise, from 0 to 270. The buttons can go on in one direction for ever. */
export const turnOf = (degrees: number): 0 | QuarterTurns =>
  (((degrees % 360) + 360) % 360) as 0 | QuarterTurns;

/** The list with one entry at another place. */
export function moved(order: readonly number[], from: number, to: number): number[] {
  const next = [...order];
  next.splice(to, 0, ...next.splice(from, 1));
  return next;
}

/** The list with one entry directly before or after another one. */
export function movedBeside(
  order: readonly number[],
  id: number,
  other: number,
  side: 'before' | 'after',
): number[] {
  if (id === other) return [...order];
  const rest = order.filter((one) => one !== id);
  return rest.toSpliced(rest.indexOf(other) + (side === 'after' ? 1 : 0), 0, id);
}

/** What the end of an operation says about single documents. */
export interface Notes {
  leftOut: readonly Exception[];
  /** The bookmarks of these documents are not in the joined file. */
  withoutBookmarks: readonly number[];
}

export const notesFrom = (result: Record<string, unknown> | null | undefined): Notes => ({
  leftOut: exceptionsFrom(result?.left_out),
  withoutBookmarks: Array.isArray(result?.without_bookmarks)
    ? result.without_bookmarks.filter((id) => typeof id === 'number')
    : [],
});

/** The words of the server for a reason. */
const reasonsInWords: Readonly<Record<string, string>> = {
  'it needs a password': 'needs_password',
  'the file is damaged': 'damaged',
  'its file is missing on the server': 'file_missing',
};

/** What a turn could not do. */
export interface Failures {
  /** The other documents are turned. */
  isPart: boolean;
  failed: readonly Exception[];
  /** The number of documents that the server has only counted. */
  more: number;
}

/**
 * The documents that failed are only in the sentence of the server about the end, also for a user who may not see
 * tasks. From any other sentence comes nothing, and the user reads it as it is.
 */
export function failuresIn(error: string): Failures | undefined {
  const sentence =
    /^(Nothing|Only a part of the documents) was changed\. Depaper could not do this for: (.+?)(?: and (\d+) more)?\.$/;
  const [, start, list = '', more = 0] = sentence.exec(error) ?? [];
  const failed = [...list.matchAll(/(\d+) \(([^)]*)\)/g)].map(([, id, words = '']) => ({
    id: Number(id),
    reason: reasonsInWords[words] ?? '',
  }));
  if (!failed.length || failed.some(({ reason }) => !reason)) return undefined;
  return { isPart: start !== 'Nothing', failed, more: Number(more) };
}

export type Titles = ReadonlyMap<number, string>;

/** The documents of a message that have their names there. */
export const namedIn = ({ leftOut, withoutBookmarks }: Notes): number[] => [
  ...new Set([...groupsOf(leftOut).values(), withoutBookmarks].flatMap((ids) => ids.slice(0, mostNamed))),
];

/** The documents with the same reason stand together. */
export function groupsOf(exceptions: readonly Exception[]): Map<string, number[]> {
  const groups = new Map<string, number[]>();
  for (const { id, reason } of exceptions) groups.set(reason, [...(groups.get(reason) ?? []), id]);
  return groups;
}

/** `more` is the number of other documents that nobody can name. */
export function listOf(ids: readonly number[], titles: Titles, text: Translate, more = 0): string {
  const names = ids
    .slice(0, mostNamed)
    .map((id) => titles.get(id) || text('untitled', { id: String(id) }))
    .join(', ');
  const rest = Math.max(ids.length - mostNamed, 0) + more;
  return rest > 0 ? text('names-and-more', { names, count: rest }) : names;
}

const reasons = {
  not_a_pdf: 'pages-not-a-pdf',
  needs_password: 'pages-needs-password',
  file_missing: 'pages-file-missing',
} as const satisfies Record<string, MessageId>;

/** One sentence for each reason. */
export function linesOfNotes(
  { leftOut, withoutBookmarks }: Notes,
  titles: Titles,
  text: Translate,
): string[] {
  const lines = [...groupsOf(leftOut)].map(([reason, ids]) =>
    text(Object.hasOwn(reasons, reason) ? reasons[reason as keyof typeof reasons] : 'pages-damaged', {
      names: listOf(ids, titles, text),
    }),
  );
  if (withoutBookmarks.length)
    lines.push(text('pages-without-bookmarks', { names: listOf(withoutBookmarks, titles, text) }));
  return lines;
}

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

/** What the end of an operation says about single documents. */
interface Listed {
  leftOut: readonly Exception[];
  /** The bookmarks of these documents are not in the joined file. */
  withoutBookmarks: readonly number[];
}

export interface Notes extends Listed {
  failed: readonly Exception[];
}

export const notesFrom = (result: Record<string, unknown> | null | undefined): Notes => ({
  failed: exceptionsFrom(result?.failed),
  leftOut: exceptionsFrom(result?.left_out),
  withoutBookmarks: Array.isArray(result?.without_bookmarks)
    ? result.without_bookmarks.filter((id) => typeof id === 'number')
    : [],
});

/** What a turn could not do. */
export interface Failures {
  /** The other documents are turned. */
  isPart: boolean;
  failed: readonly Exception[];
  /** The number of documents that the server has only counted. */
  more: number;
}

/** Only a few failures fit in the message to the sender. */
export function liveFailures(value: Record<string, unknown>): Failures | undefined {
  const failed = exceptionsFrom(value.failed);
  const { partial, more } = value;
  if (
    !failed.length ||
    typeof partial !== 'boolean' ||
    typeof more !== 'number' ||
    !Number.isSafeInteger(more) ||
    more < 0
  )
    return undefined;
  return { isPart: partial, failed, more };
}

export type Titles = ReadonlyMap<number, string>;

/** The documents of a message that have their names there. */
export const namedIn = ({ leftOut, withoutBookmarks }: Listed): number[] => [
  ...new Set([...groupsOf(leftOut).values(), withoutBookmarks].flatMap((ids) => ids.slice(0, mostNamed))),
];

/** The documents with the same reason stand together. */
export function groupsOf(exceptions: readonly Exception[]): Map<string, number[]> {
  const groups = new Map<string, number[]>();
  for (const { id, reason } of exceptions) {
    const ids = groups.get(reason);
    if (ids) ids.push(id);
    else groups.set(reason, [id]);
  }
  return groups;
}

/** `more` is the number of other documents that nobody can name. One without an entry in `titles` can have a title. */
export function listOf(ids: readonly number[], titles: Titles, text: Translate, more = 0): string {
  const names = ids
    .slice(0, mostNamed)
    .map((id) => titles.get(id) || text(titles.has(id) ? 'untitled' : 'document-number', { id: String(id) }))
    .join(', ');
  const rest = Math.max(ids.length - mostNamed, 0) + more;
  return rest > 0 ? text('names-and-more', { names, count: rest }) : names;
}

const reasons = {
  workflow_failed: 'run-failed-for',
  uncertain: 'run-uncertain-for',
  ocr_failed: 'zones-failed-for',
  damaged: 'pages-damaged',
  wrong_password: 'pages-wrong-password',
  no_password: 'pages-no-password',
  no_such_page: 'pages-no-such-page',
  no_pages_left: 'pages-no-pages-left',
  not_a_pdf: 'pages-not-a-pdf',
  needs_password: 'pages-needs-password',
  file_missing: 'pages-file-missing',
} as const satisfies Record<string, MessageId>;

/** One sentence for each reason. */
export function linesOfNotes(
  { leftOut, withoutBookmarks }: Listed,
  titles: Titles,
  text: Translate,
): string[] {
  const lines = [...groupsOf(leftOut)].map(([reason, ids]) =>
    text(Object.hasOwn(reasons, reason) ? reasons[reason as keyof typeof reasons] : 'pages-unknown-reason', {
      names: listOf(ids, titles, text),
    }),
  );
  if (withoutBookmarks.length)
    lines.push(text('pages-without-bookmarks', { names: listOf(withoutBookmarks, titles, text) }));
  return lines;
}

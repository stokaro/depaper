/** The entries of a form in the form that can be stored, and back. */

import type { Document } from '../../api/client.ts';
import { type Draft, refreshAfter } from '../draft.ts';
import type { AllTyped, Fields } from '../save-document.ts';
import type { Entries, Pairs } from './kept.ts';
import { keepEntries, openDocument } from './list.ts';

const pairsOf = (fields: object): Pairs =>
  Object.entries(fields).map(([name, value]) => (value === undefined ? [name] : [name, value]));
/** A pair without a value must stay: it takes a custom field away. */
const fieldsIn = <Known extends object>(pairs: Pairs) =>
  Object.fromEntries(pairs.map(([name, value]) => [name, value])) as Partial<Known>;

type Changes = Pick<Draft<Fields>, 'edits' | 'bases'>;
const changesOf = ({ edits, bases }: Changes) => ({ edits: pairsOf(edits), bases: pairsOf(bases) });
const changesIn = ({ edits, bases }: { edits: Pairs; bases: Pairs }, stored: Fields): Draft<Fields> => ({
  stored,
  edits: fieldsIn(edits),
  bases: fieldsIn(bases),
});

export interface FormEntries {
  draft: Draft<Fields>;
  version: number;
  typed: AllTyped;
  lost: Draft<Fields> | undefined;
}

const nothing = { edits: [], bases: [], typed: [] };

function change(id: number, part: Partial<Entries>, modified: string): void {
  const next: Entries = { ...nothing, modified, ...openDocument(id)?.entries, ...part };
  const isEmpty = !next.edits.length && !next.typed.length && !next.lost && !next.note;
  keepEntries(id, isEmpty ? undefined : next);
}

/** `modified` is the state of the document that the user has seen. */
export const keepForm = (id: number, { draft, version, typed, lost }: FormEntries, modified: string): void =>
  change(
    id,
    {
      ...changesOf(draft),
      textVersion: 'content' in draft.edits || (lost && 'content' in lost.edits) ? version : undefined,
      typed: pairsOf(typed),
      lost: lost && changesOf(lost),
      modified,
    },
    modified,
  );

export const keepNote = (id: number, note: string, modified: string, noteAfter?: number): void =>
  change(id, { note: note.trim() ? note : undefined, noteAfter }, modified);

export const newestNote = (document: Document) => Math.max(0, ...document.notes.map((one) => one.id));

/** Compare only with newer notes from this author. Another user can write the same words. */
export function hasPosted(document: Document, user: number): boolean {
  const { note, noteAfter } = openDocument(document.id)?.entries ?? {};
  return (
    noteAfter !== undefined &&
    document.notes.some((one) => one.id > noteAfter && one.user?.id === user && one.note === note?.trim())
  );
}

export const keptNote = (id: number): string => openDocument(id)?.entries?.note ?? '';

/** The entries over the present state of the document. Somebody can have changed it since. */
export function keptForm(
  id: number,
  stored: Fields,
  version: number,
): (FormEntries & { modified: string }) | undefined {
  const entries = openDocument(id)?.entries;
  if (!entries) return undefined;
  const lost = entries.lost && changesIn(entries.lost, stored);
  return {
    version: entries.textVersion ?? version,
    draft: refreshAfter(changesIn(entries, stored), stored, lost),
    typed: fieldsIn<AllTyped>(entries.typed) as AllTyped,
    lost,
    modified: entries.modified,
  };
}

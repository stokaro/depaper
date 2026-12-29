/** The rules of the open documents: how many there are, and what happens to their entries. */

import { protect, type Unsaved } from '../../parts/unsaved.tsx';
import { type Entries, hasOpen, type OpenDocument, openDocuments, setOpen, subscribeToOpen } from './kept.ts';
import { saveKept } from './save-kept.ts';

/** More would be a second list of documents. */
const most = 5;

export const openDocument = (id: number): OpenDocument | undefined =>
  openDocuments().find((document) => document.id === id);

export function chooseVersion(id: number, version: number | undefined): void {
  setOpen(openDocuments().map((one) => (one.id === id ? { ...one, version } : one)));
}

/** Closes these documents. Their entries go too, so the user has said yes to that, or has saved them. */
export function closeDocuments(ids: readonly number[]): void {
  setOpen(openDocuments().filter(({ id }) => !ids.includes(id)));
}

/** A direct address or a reload can reach the sixth document without going through the router. */
export function needsRoom(id: number): number | undefined {
  if (openDocument(id) || openDocuments().length < most) return undefined;
  const last = openDocuments().at(-1);
  return last?.entries ? last.id : undefined;
}

/** Notes that the page shows this document. An open one keeps its place, so that the list does not jump. */
export function noteOpen({ id, title, list, isMissing }: Omit<OpenDocument, 'entries'>): void {
  const known = openDocument(id);
  if (known) {
    if (known.title !== title || known.isMissing !== isMissing || (list !== undefined && known.list !== list))
      setOpen(
        openDocuments().map((one) =>
          one.id === id ? { ...one, title, list: list ?? one.list, isMissing } : one,
        ),
      );
    return;
  }
  const all = [{ id, title, list, isMissing }, ...openDocuments()];
  if (!needsRoom(id)) setOpen(all.slice(0, most));
}

/** Closes documents that are gone or hidden. One with entries stays, so that the user can copy them. */
export function closeGone(ids: readonly number[]): readonly number[] {
  const gone = openDocuments().filter(({ id, entries }) => !entries && ids.includes(id));
  if (gone.length) closeDocuments(gone.map(({ id }) => id));
  return gone.map(({ id }) => id);
}

/** Takes over the present titles of these documents. A document without one is gone, and closes. */
export function compareWith(ids: readonly number[], titles: ReadonlyMap<number, string>): readonly number[] {
  const isOther = ({ id, title }: OpenDocument) => titles.has(id) && titles.get(id) !== title;
  if (openDocuments().some(isOther))
    setOpen(openDocuments().map((one) => ({ ...one, title: titles.get(one.id) ?? one.title })));
  return closeGone(ids.filter((id) => !titles.has(id)));
}

/** Keeps the entries of an open document, or forgets them. A closed one has none. */
export function keepEntries(id: number, entries: Entries | undefined): void {
  const known = openDocument(id);
  if (!known || (!known.entries && !entries)) return;
  setOpen(openDocuments().map((one) => (one.id === id ? { ...one, entries } : one)));
}

/** The document that closes when the user goes to this address. */
function pushedOutAt(pathname: string): OpenDocument | undefined {
  const [, id] = /^\/documents\/(\d+)(?:\/|$)/.exec(pathname) ?? [];
  if (!id || openDocument(Number(id)) || openDocuments().length < most) return undefined;
  return openDocuments().at(-1);
}

/** What the browser and the router ask about, for each document with entries. */
const guards = new Map<number, () => void>();

function guard({ id }: OpenDocument): () => void {
  const title = () => openDocument(id)?.title ?? '';
  const save = async () => {
    const isSaved = await saveKept(id);
    if (isSaved) closeDocuments([id]);
    return isSaved;
  };
  const unsaved: Unsaved = {
    isDocument: true,
    path: `/documents/${id}`,
    leaving: {
      current: {
        title: (text) => text('open-ask', { title: title() }),
        reason: (text) => text('open-ask-oldest', { count: most }),
        isKept: ({ pathname }) => pushedOutAt(pathname)?.id !== id,
        get save() {
          return openDocument(id)?.isMissing ? undefined : save;
        },
        drop: () => closeDocuments([id]),
      },
    },
  };
  return protect(unsaved);
}

function guardAll(): void {
  const withEntries = openDocuments().filter(({ entries }) => entries);
  for (const [id, release] of guards) {
    if (withEntries.some((one) => one.id === id)) continue;
    release();
    guards.delete(id);
  }
  for (const one of withEntries) if (!guards.has(one.id)) guards.set(one.id, guard(one));
}

subscribeToOpen(guardAll);
if (hasOpen()) guardAll();

/**
 * The documents that this tab has open, with the entries that nobody has saved. This small part belongs to the
 * start of the interface, because what another user has left here must go before anything is drawn.
 */

import { basePath } from '../../address.ts';

/** The changed fields as pairs. A pair without a value is a custom field that goes away. */
export type Pairs = [name: string, value?: unknown][];

/** What the user has entered. Never the document itself, because all of this can be on the disk of the computer. */
export interface Entries {
  edits: Pairs;
  /** The file that the user was correcting, even if a newer one has the same words. */
  textVersion?: number | undefined;
  /** What the server had when the user began with each field. */
  bases: Pairs;
  /** Texts that are no choice yet. */
  typed: Pairs;
  /** The changes of a save without an answer. */
  lost?: { edits: Pairs; bases: Pairs } | undefined;
  /** The text of a note. */
  note?: string | undefined;
  /** Newest note before an attempt for which no answer came. */
  noteAfter?: number | undefined;
  /** The state of the document that the user has seen. */
  modified: string;
}

export interface OpenDocument {
  id: number;
  title: string;
  /** A file chosen in the menu. Without a choice the page follows the newest file. */
  version?: number | undefined;
  /** The last lookup found that access was lost. Keep the entries for a later visit. */
  isMissing?: boolean | undefined;
  /** The query of the list that the user came from. */
  list?: string | undefined;
  entries?: Entries | undefined;
}

/** What waits for an answer of the user, because entries would get lost. */
export type Closing = { ids: readonly number[]; stay?: () => void } | 'all' | 'sign-out';

const place = `depaper.open ${basePath}`;
/** Another form of the data in another version of the interface counts as nothing. */
const version = 1;

let user = 0;
let documents: readonly OpenDocument[] = [];
let asked: Closing | undefined;
let timer: ReturnType<typeof setTimeout> | undefined;
const listeners = new Set<() => void>();
const tell = () => listeners.forEach((listener) => void listener());

/** The newest document is the first one. */
export const openDocuments = (): readonly OpenDocument[] => documents;

/** An edit stays on the file it came from even when the page usually follows new uploads. */
export function selectedVersion(id: number) {
  const open = documents.find((one) => one.id === id);
  return open?.entries?.textVersion ?? open?.version;
}

export const hasOpen = (): boolean => documents.length > 0;
export const askedToClose = (): Closing | undefined => asked;

export function subscribeToOpen(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

let failed = false;
export const storageFailed = (): boolean => failed;
const report = (next: boolean) => {
  if (next === failed) return;
  failed = next;
  tell();
};

function write(): void {
  clearTimeout(timer);
  timer = undefined;
  try {
    if (!documents.length) sessionStorage.removeItem(place);
    else sessionStorage.setItem(place, JSON.stringify({ version, user, documents }));
    report(false);
  } catch {
    // A failed write leaves the previous drafts intact. Still remove anything the user closed.
    try {
      const previous = JSON.parse(sessionStorage.getItem(place) ?? '{}');
      if (previous.user === user && Array.isArray(previous.documents)) {
        const kept = previous.documents.filter((one: OpenDocument) =>
          documents.some(({ id }) => one.id === id),
        );
        if (kept.length < previous.documents.length)
          sessionStorage.setItem(place, JSON.stringify({ version, user, documents: kept }));
      }
    } catch {
      // The browser can deny all access to storage.
    }
    report(documents.length > 0);
  }
}

export function setOpen(next: readonly OpenDocument[]): void {
  if (!user) return;
  const isLess = next.length < documents.length;
  documents = next;
  // What the user has closed goes at once. A letter can wait for the next one.
  if (isLess) write();
  else timer ??= setTimeout(write, 300);
  tell();
}

export function askToClose(closing: Closing | undefined): void {
  asked = closing;
  tell();
}

export function forgetOpen(): void {
  user = 0;
  asked = undefined;
  documents = [];
  failed = false;
  forgetStored();
  tell();
}

/** Sign-out in another tab stops storage until the server confirms the account again. */
export function resumeOpen(id: number): void {
  if (!user) beginOpen(id);
}

/** Takes everything out of the browser, and leaves the page as it is. */
function forgetStored(): void {
  clearTimeout(timer);
  timer = undefined;
  try {
    sessionStorage.removeItem(place);
  } catch {
    // There is nothing then.
  }
}

/** A partial write or an older browser tab can leave an unreadable draft. */
const pairs = (value: unknown) =>
  Array.isArray(value) &&
  value.every((pair) => Array.isArray(pair) && typeof pair[0] === 'string' && pair.length <= 2);

function readable(one: OpenDocument): boolean {
  if (!one || !Number.isSafeInteger(one.id) || one.id <= 0 || typeof one.title !== 'string') return false;
  if (one.version !== undefined && (!Number.isSafeInteger(one.version) || one.version <= 0)) return false;
  if (one.list !== undefined && typeof one.list !== 'string') return false;
  const entry = one.entries;
  if (entry === undefined) return true;
  return (
    !!entry &&
    typeof entry.modified === 'string' &&
    (entry.textVersion === undefined || (Number.isSafeInteger(entry.textVersion) && entry.textVersion > 0)) &&
    pairs(entry.edits) &&
    pairs(entry.bases) &&
    pairs(entry.typed) &&
    (entry.noteAfter === undefined || Number.isSafeInteger(entry.noteAfter)) &&
    (entry.note === undefined || typeof entry.note === 'string') &&
    (entry.lost === undefined || (!!entry.lost && pairs(entry.lost.edits) && pairs(entry.lost.bases)))
  );
}

/** Older tabs kept the text but did not say which file it came from. */
export function hasUnboundText(entry?: Entries): boolean {
  if (!entry || entry.textVersion !== undefined) return false;
  const isText = ([name]: Pairs[number]) => name === 'content';
  return entry.edits.some(isText) || !!entry.lost?.edits.some(isText);
}

/** Begins with what this user has left in this tab, and removes what somebody else has. */
export function beginOpen(id: number): void {
  clearTimeout(timer);
  timer = undefined;
  asked = undefined;
  documents = [];
  user = id;
  failed = false;
  try {
    const kept = JSON.parse(sessionStorage.getItem(place) ?? '{}');
    if (kept.user === id && kept.version === version && Array.isArray(kept.documents)) {
      documents = kept.documents.filter(readable);
      for (const one of documents) if (hasUnboundText(one.entries)) one.isMissing = true;
      if (documents.length !== kept.documents.length) write();
    } else forgetStored();
  } catch {
    forgetStored();
  }
  addEventListener('pagehide', () => timer && write(), { once: true });
}

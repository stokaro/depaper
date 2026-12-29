/** The way of the entries of a document to the server. The page of the document need not be open for it. */

import type { QueryClient } from '@tanstack/react-query';
import { api, body, type Document, RequestError } from '../api/client.ts';
import {
  customFieldsQuery,
  documentQuery,
  isStillSeen,
  loadCustomFields,
  withAccess,
} from '../api/queries.ts';
import { answerLimit } from '../api/server-state.ts';
import { rememberLatest } from '../api/start-queries.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { isUnclear, type Unclear } from '../parts/unclear.ts';
import {
  atCustomFields,
  type CustomEntries,
  type CustomKey,
  customIdOf,
  entriesOf,
  isCustomKey,
  listWith,
} from './custom-fields.ts';
import {
  conflicts,
  type Draft,
  hasArrived,
  isChanged,
  leaveOut,
  refreshAfter,
  shown,
  stillUnanswered,
  Unanswered,
} from './draft.ts';
import type { Names } from './names.ts';
import { MoreTagsGo, newestTags } from './newest-tags.ts';
import { shownVersion } from './shown-version.ts';
import { compareTags, differences, goneWithInbox, leftBelowRemoved } from './tag-changes.ts';
import type { CustomFields } from './use-custom-fields.ts';

/** The fields that each document has. */
export type OwnFields = Pick<
  Document,
  'title' | 'archive_serial_number' | 'correspondent' | 'document_type' | 'storage_path' | 'tags' | 'content'
> & { created: string | Unclear };

export type Fields = OwnFields & CustomEntries;

export const fieldsOf = (document: Document): Fields => ({
  title: document.title,
  archive_serial_number: document.archive_serial_number,
  created: document.created,
  correspondent: document.correspondent,
  document_type: document.document_type,
  storage_path: document.storage_path,
  tags: document.tags,
  content: document.content,
  ...entriesOf(document.custom_fields),
});

/** The section of the page that has this field. */
export const sectionOf = (name: keyof Fields) => (name === 'content' ? 'content' : 'details');

/** What the user has typed into a field with choices and what is no value yet. */
export type AllTyped = { [Name in keyof Fields]?: Typed };

/** The fields with an entry that is no value: a part of a date, or a name that does not exist. */
export function openFields(draft: Draft<Fields>, typed: AllTyped): (keyof Fields)[] {
  const isOpen = (name: keyof Fields) => isUnclear(draft.edits[name]) || typed[name] !== undefined;
  const names = Object.keys({ ...draft.edits, ...typed }) as (keyof Fields)[];
  return names.filter(isOpen);
}

/** A field needs the user before anything can be saved. Nothing was sent. */
export class Stop extends Error {
  readonly field: keyof Fields;
  /** Somebody else has saved this field too, or the entry is not complete. */
  readonly reason: 'conflict' | 'open';

  constructor(field: keyof Fields, reason: Stop['reason']) {
    super(`${reason}: ${field}`);
    this.field = field;
    this.reason = reason;
  }
}

function stopAt(reason: Stop['reason'], [field]: (keyof Fields)[]): void {
  if (field) throw new Stop(field, reason);
}

/** So often a save begins again because somebody else was faster. */
const mostTries = 5;

/** The body of the request for these changes of the newest state of the document. */
function requestOf(now: Document, edits: Partial<Fields>, known: Names['tag']) {
  const own = Object.fromEntries(Object.entries(edits).filter(([name]) => !isCustomKey(name)));
  const { tags } = edits;
  // A list never takes a tag away that this user cannot see. The user has confirmed these ones.
  const hidden = tags && known ? now.tags.filter((id) => !tags.includes(id) && !known.has(id)) : [];
  const custom_fields = listWith(now.custom_fields, edits);
  return {
    ...(own as Partial<Omit<OwnFields, 'created'>> & { created?: string }),
    ...(custom_fields && { custom_fields }),
    ...(hidden.length > 0 && { remove_tags: hidden }),
  };
}

/** The tags that the server would remove without a word, because they belong to one that the user has removed. */
export const leftTagsOf = (draft: Draft<Fields>, tags: Names['tag']) =>
  tags ? leftBelowRemoved(draft.stored.tags, shown(draft).tags, tags) : undefined;

/** Whether another tag can go away with one that this save removes. It depends on the present tree. */
export function mayLoseTags(draft: Draft<Fields>, tags: Names['tag'], removesInboxTags: boolean): boolean {
  const before = draft.stored.tags;
  const left = before.filter((id) => shown(draft).tags.includes(id));
  // As long as the tags did not load, each one can be an inbox tag.
  const hasInbox = removesInboxTags && left.some((id) => !tags || tags.get(id)?.is_inbox_tag);
  return hasInbox ? left.length > 1 : left.length > 0 && left.length < before.length;
}

/** The fields that wait for a decision of the user. */
export const undecided = (draft: Draft<Fields>, tags: Names['tag']): (keyof Fields)[] => [
  ...conflicts(draft),
  ...(leftTagsOf(draft, tags) ? (['tags'] as const) : []),
];

/** The changed custom fields that do not exist anymore, so that nobody can save them. */
export const deletedOf = ({ edits }: Draft<Fields>, fields: CustomFields): CustomKey[] =>
  Object.keys(edits)
    .filter(isCustomKey)
    .filter((key) => !!fields && edits[key] !== undefined && !fields.has(customIdOf(key) ?? 0));

/** Whether a changed custom field went away from the document. Perhaps somebody has deleted the field itself. */
export const hasLostField = (draft: Draft<Fields>): boolean =>
  conflicts(draft).some((name) => isCustomKey(name) && draft.stored[name] === undefined);

/** The tags that go away with an inbox tag, if the settings want that. */
export const inboxTagsOf = (one: Draft<Fields>, known: Names['tag'], removesInboxTags: boolean) =>
  removesInboxTags && known && isChanged(one)
    ? goneWithInbox(one.stored.tags, shown(one).tags, known)
    : undefined;

export interface SaveOrder {
  /** The file the user read. Shared fields alone can follow the latest file. */
  version: number | undefined;
  /** A save from the sidebar cannot leave an unsaved field on the page. */
  closing?: boolean;
  entries: Draft<Fields>;
  open: (keyof Fields)[];
  /** The changes of a save before, if the server did not answer to it. */
  lost: Draft<Fields> | undefined;
  /** The page has said that these tags go away with an inbox tag. */
  announced: readonly number[];
  /** The tags with a name, as in `Names`. */
  tags: Names['tag'];
  fields: CustomFields;
  removesInboxTags: boolean;
  /** Gets each newer state of the server that the save has found, before the changes go out. */
  onNewer: (now: Fields) => void;
}

async function newestFields(queries: QueryClient, known: CustomFields): Promise<CustomFields> {
  try {
    const newest = await loadCustomFields(answerLimit());
    queries.setQueryData(customFieldsQuery.queryKey, newest);
    return newest;
  } catch {
    return known;
  }
}

/** This asks directly: a shared query starts again whenever the server comes back. */
const newestState = async (id: number, version: number | undefined) =>
  body(
    await api.GET('/api/documents/{id}/', {
      params: { path: { id }, query: { ...withAccess, ...(version !== undefined && { version }) } },
      signal: answerLimit(),
    }),
  );

/** Keep the latest text separate even when a save of an older version changes shared fields. */
export function rememberDocument(queries: QueryClient, answer: Document, version: number | undefined) {
  const { id } = answer;
  if (version !== undefined) queries.setQueryData(documentQuery(id, version).queryKey, answer);
  rememberLatest(queries, answer, version);
}

/**
 * Sends the changed fields. `Stop` means that the user has to do something first, and `Unanswered` that nobody
 * knows whether the server has them.
 */
export async function saveDocument(
  id: number,
  queries: QueryClient,
  { entries, version, open, lost, announced, tags, fields, removesInboxTags, onNewer, closing }: SaveOrder,
) {
  const { queryKey } = documentQuery(id);
  // These reads and the write bypass the page query. A missing document
  // should lock the page now, even when the outcome of an earlier save is unknown.
  const checkAccess = (error: unknown) => {
    if (error instanceof RequestError && error.kind === 'missing')
      void queries.invalidateQueries({ queryKey });
  };
  stopAt('open', open);
  let known = tags;
  let refusedAt: string | undefined;
  let present = fields;
  // The value of somebody else can be in a section that the user does not see. Only a decision counts.
  stopAt('conflict', undecided(leaveOut(entries, deletedOf(entries, present)), known));
  let all = entries;
  for (let tries = 1; ; tries += 1) {
    // Somebody else may have saved a moment ago. If it is the same field, the user decides first.
    const now = await newestState(id, version).catch((error) => {
      checkAccess(error);
      throw stillUnanswered(error, lost);
    });
    all = refreshAfter(all, fieldsOf(now), lost);
    onNewer(fieldsOf(now));
    rememberDocument(queries, now, version);
    if (hasLostField(leaveOut(all, deletedOf(all, present)))) present = await newestFields(queries, present);
    const deletedBefore = deletedOf(all, present);
    if (closing && deletedBefore[0]) throw new Stop(deletedBefore[0], 'open');
    const latest = leaveOut(all, deletedBefore);
    const { edits } = latest;
    // Somebody can have added a tag or moved one, and the page can have heard of it before the click or not
    // at all. So only the present tree counts. Null means no right to see tags.
    if (
      known !== null &&
      isChanged(latest) &&
      (mayLoseTags(latest, known, removesInboxTags) || (refusedAt !== undefined && removesInboxTags))
    )
      known = await newestTags(queries);
    stopAt('conflict', undecided(latest, known));
    if (!isChanged(latest)) return { answer: now, sent: edits, known, tagChanges: [], skippedInbox: false };
    // A private inbox tag can block even a title edit. After a refusal on the same
    // revision, keep those tags and still check every explicit removal.
    const skippedInbox =
      removesInboxTags && refusedAt === now.modified && (!known || now.tags.some((id) => !known?.has(id)));
    const removeInbox = removesInboxTags && !skippedInbox;
    const below = inboxTagsOf(latest, known, removeInbox)?.tags ?? [];
    if (below.some((id) => !announced.includes(id))) throw new MoreTagsGo();
    const expected = now.tags.filter(
      (id) =>
        (edits.tags && !edits.tags.includes(id)) ||
        (removeInbox && (known?.get(id)?.is_inbox_tag || below.includes(id))),
    );
    const json = requestOf(now, edits, known);
    const query = { ...withAccess, version: version ?? shownVersion(now), unchanged_since: now.modified };
    let answer: Document | { id: number };
    try {
      const saved = await api.PATCH('/api/documents/{id}/', {
        params: { path: { id }, query },
        body: {
          ...json,
          ...(removeInbox && { remove_inbox_tags: true }),
          ...((removeInbox || expected.length > 0) && { expected_removed_tags: expected }),
        },
      });
      // Somebody has saved between the two requests. The next round has the new state.
      if (saved.response.status === 409 && tries < mostTries) {
        refusedAt = now.modified;
        continue;
      }
      const error = atCustomFields(saved.error, json.custom_fields);
      answer = body({ ...saved, error });
    } catch (error) {
      checkAccess(error);
      if (!(error instanceof RequestError)) throw error;
      if (Object.keys(error.reasons).some(isCustomKey) && tries < mostTries) {
        // The reason can be that a field does not exist anymore. Then the rest can still be saved.
        present = await newestFields(queries, present);
        if (deletedOf(all, present).length > deletedBefore.length) continue;
      }
      if (error.kind !== 'away') throw error;
      // The server can have the changes, although no answer came.
      const after = await newestState(id, version).catch((error) => {
        checkAccess(error);
        return undefined;
      });
      if (!after || !hasArrived(latest, fieldsOf(after))) throw new Unanswered(latest);
      answer = after;
    }
    const request = { before: now.tags, shown: shown(latest).tags };
    // Who may not see tags has none on the page.
    if (known === null || !isStillSeen(answer) || !differences({ ...request, after: answer.tags }).length)
      return { answer, sent: edits, known, tagChanges: [], skippedInbox };
    // The save is done. Without an answer, the page says what it can with the names that it knows.
    known = await newestTags(queries).catch(() => known);
    // Without any names, nobody can choose a tag on the page.
    const changes = known && compareTags({ ...request, after: answer.tags }, known, removeInbox);
    return { answer, sent: edits, known, tagChanges: changes ?? [], skippedInbox };
  }
}

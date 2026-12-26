import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { api, body, type Document, RequestError } from '../api/client.ts';
import {
  customFieldsQuery,
  documentQuery,
  isStillSeen,
  loadCustomFields,
  tagsQuery,
  withAccess,
} from '../api/queries.ts';
import { answerLimit } from '../api/server-state.ts';
import { notify } from '../notices/store.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { useIsHere } from '../parts/here.ts';
import { isUnclear, type Unclear } from '../parts/unclear.ts';
import { useUnsaved } from '../parts/unsaved.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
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
  edit,
  hasArrived,
  isChanged,
  keepOwn,
  leaveOut,
  newDraft,
  refresh,
  refreshAfter,
  shown,
  stillUnanswered,
  Unanswered,
} from './draft.ts';
import type { Names } from './names.ts';
import { MoreTagsGo, newestTags } from './newest-tags.ts';
import { shownVersion } from './shown-version.ts';
import {
  compareTags,
  differences,
  goneWithInbox,
  keepLeft,
  leftBelowRemoved,
  removeLeft,
} from './tag-changes.ts';
import { tagWords } from './tag-words.ts';
import type { CustomFields } from './use-custom-fields.ts';

/** The fields that each document has. */
export type OwnFields = Pick<
  Document,
  'title' | 'archive_serial_number' | 'correspondent' | 'document_type' | 'storage_path' | 'tags' | 'content'
> & { created: string | Unclear };

export type Fields = OwnFields & CustomEntries;

const fieldsOf = (document: Document): Fields => ({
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

/** What the user has typed into a field with choices and what is no value yet. */
type AllTyped = { [Name in keyof Fields]?: Typed };

/** The fields with an entry that is no value: a part of a date, or a name that does not exist. */
function openFields(draft: Draft<Fields>, typed: AllTyped): (keyof Fields)[] {
  const isOpen = (name: keyof Fields) => isUnclear(draft.edits[name]) || typed[name] !== undefined;
  const names = Object.keys({ ...draft.edits, ...typed }) as (keyof Fields)[];
  return names.filter(isOpen);
}

/** A field needs the user before anything can be saved. Nothing was sent. */
class Stop extends Error {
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

/** What happens after a save: nothing, the next document, or the way back to the list. */
export type AfterSave = () => void;

interface Saved {
  entries: Draft<Fields>;
  open: (keyof Fields)[];
  /** The changes of a save before, if the server did not answer to it. */
  lost: Draft<Fields> | undefined;
  /** The page has said that these tags go away with an inbox tag. */
  announced: readonly number[];
  then?: AfterSave;
}

interface Moves {
  /** The own access is gone with a save. */
  onNoAccess: () => void;
  /** Shows the section of a field. The field then takes the focus. */
  onSeek: (field: keyof Fields) => void;
  /** The tags with a name, as in `Names`. */
  tags: Names['tag'];
  fields: CustomFields;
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
const leftTagsOf = (draft: Draft<Fields>, tags: Names['tag']) =>
  tags ? leftBelowRemoved(draft.stored.tags, shown(draft).tags, tags) : undefined;

/** Whether another tag can go away with one that this save removes. It depends on the present tree. */
function mayLoseTags(draft: Draft<Fields>, tags: Names['tag'], removesInboxTags: boolean): boolean {
  const before = draft.stored.tags;
  const left = before.filter((id) => shown(draft).tags.includes(id));
  // As long as the tags did not load, each one can be an inbox tag.
  const hasInbox = removesInboxTags && left.some((id) => !tags || tags.get(id)?.is_inbox_tag);
  return hasInbox ? left.length > 1 : left.length > 0 && left.length < before.length;
}

/** Milliseconds. Nobody tells about another tree, so a page with a removed tag asks again after this time. */
const pauseOfTags = 30_000;

/** The fields that wait for a decision of the user. */
const undecided = (draft: Draft<Fields>, tags: Names['tag']): (keyof Fields)[] => [
  ...conflicts(draft),
  ...(leftTagsOf(draft, tags) ? (['tags'] as const) : []),
];

/** The changed custom fields that do not exist anymore, so that nobody can save them. */
const deletedOf = ({ edits }: Draft<Fields>, fields: CustomFields): CustomKey[] =>
  Object.keys(edits)
    .filter(isCustomKey)
    .filter((key) => !!fields && edits[key] !== undefined && !fields.has(customIdOf(key) ?? 0));

/** Whether a changed custom field went away from the document. Perhaps somebody has deleted the field itself. */
const hasLostField = (draft: Draft<Fields>): boolean =>
  conflicts(draft).some((name) => isCustomKey(name) && draft.stored[name] === undefined);

/** The entries of the user over a document, and the way to the server. */
export function useDocumentForm(document: Document, { onNoAccess, onSeek, tags, fields }: Moves) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const removesInboxTags = usePreference('document_editing.remove_inbox_tags');
  const { id } = document;
  const [draft, setDraft] = useState<Draft<Fields>>(() => newDraft(fieldsOf(document)));
  const [seen, setSeen] = useState(document);
  /** What the last save has sent, until it is known whether the server got it. */
  const [lost, setLost] = useState<Draft<Fields>>();
  if (seen !== document) {
    // The document was loaded again, and somebody else may have changed it.
    setSeen(document);
    const answer = fieldsOf(document);
    setDraft(refreshAfter(draft, answer, lost));
    if (lost && hasArrived(lost, answer)) setLost(undefined);
  }
  const [typed, setTyped] = useState<AllTyped>({});
  const current = useRef({ draft, typed });
  useLayoutEffect(() => {
    current.current = { draft, typed };
  });
  const hasChanges = isChanged(draft) || Object.keys(typed).length > 0;
  const deleted = deletedOf(draft, fields);
  /** The entries that can be saved. */
  const possible = leaveOut(draft, deleted);
  const path = `/documents/${id}`;
  const forget = useUnsaved(hasChanges, path);
  const isHere = useIsHere(path, true);
  /** The field that a save has stopped at. It waits for the focus. */
  const [sought, setSought] = useState<keyof Fields>();
  const seek = (field: keyof Fields) => {
    setSought(field);
    onSeek(field);
  };

  // The user can then read before the save what goes away.
  useQuery({
    ...tagsQuery,
    enabled: !!tags && isChanged(draft) && mayLoseTags(draft, tags, removesInboxTags),
    staleTime: 0,
    refetchInterval: pauseOfTags,
  });

  const newestFields = async (known: CustomFields): Promise<CustomFields> => {
    try {
      const newest = await loadCustomFields(answerLimit());
      queries.setQueryData(customFieldsQuery.queryKey, newest);
      return newest;
    } catch {
      return known;
    }
  };
  const mayBeDeleted = hasLostField(possible);
  useEffect(() => {
    if (mayBeDeleted) queries.invalidateQueries({ queryKey: customFieldsQuery.queryKey });
  }, [mayBeDeleted, queries]);

  const { queryKey } = documentQuery(id);
  // This asks directly: a shared query starts again whenever the server comes back.
  const newestState = async () =>
    body(
      await api.GET('/api/documents/{id}/', {
        params: { path: { id }, query: withAccess },
        signal: answerLimit(),
      }),
    );
  const inboxTagsOf = (one: Draft<Fields>, known: Names['tag']) =>
    removesInboxTags && known && isChanged(one)
      ? goneWithInbox(one.stored.tags, shown(one).tags, known)
      : undefined;
  const save = useMutation({
    mutationFn: async ({ entries, open, lost, announced }: Saved) => {
      stopAt('open', open);
      let known = tags;
      let present = fields;
      // The value of somebody else can be in a section that the user does not see. Only a decision counts.
      stopAt('conflict', undecided(leaveOut(entries, deletedOf(entries, present)), known));
      let all = entries;
      for (let tries = 1; ; tries += 1) {
        // Somebody else may have saved a moment ago. If it is the same field, the user decides first.
        const now = await newestState().catch((error) => {
          throw stillUnanswered(error, lost);
        });
        all = refreshAfter(all, fieldsOf(now), lost);
        // The page goes the same step. It shows another value at its field, and its merged lists are the ones
        // that are sent now. It goes at once, because the next answer can be faster than a later render. The
        // changes of somebody else would then look like entries of the user.
        flushSync(() => setDraft((present) => refreshAfter(present, fieldsOf(now), lost)));
        queries.setQueryData(queryKey, now);
        if (hasLostField(leaveOut(all, deletedOf(all, present)))) present = await newestFields(present);
        const deletedBefore = deletedOf(all, present);
        const latest = leaveOut(all, deletedBefore);
        const { edits } = latest;
        // Somebody can have added a tag or moved one, and the page can have heard of it before the click or not
        // at all. So only the present tree counts. Null means no right to see tags.
        if (known !== null && isChanged(latest) && mayLoseTags(latest, known, removesInboxTags))
          known = await newestTags(queries);
        stopAt('conflict', undecided(latest, known));
        if (!isChanged(latest)) return { answer: now, sent: edits, known, tagChanges: [] };
        if (inboxTagsOf(latest, known)?.tags.some((id) => !announced.includes(id))) throw new MoreTagsGo();
        const json = requestOf(now, edits, known);
        const query = { ...withAccess, version: shownVersion(now), unchanged_since: now.modified };
        let answer: Document | { id: number };
        try {
          const saved = await api.PATCH('/api/documents/{id}/', {
            params: { path: { id }, query },
            body: { ...json, ...(removesInboxTags && { remove_inbox_tags: true }) },
          });
          // Somebody has saved between the two requests. The next round has the new state.
          if (saved.response.status === 409 && tries < mostTries) continue;
          const error = atCustomFields(saved.error, json.custom_fields);
          answer = body({ ...saved, error });
        } catch (error) {
          if (!(error instanceof RequestError)) throw error;
          if (Object.keys(error.reasons).some(isCustomKey) && tries < mostTries) {
            // The reason can be that a field does not exist anymore. Then the rest can still be saved.
            present = await newestFields(present);
            if (deletedOf(all, present).length > deletedBefore.length) continue;
          }
          if (error.kind !== 'away') throw error;
          // The server can have the changes, although no answer came.
          const after = await newestState().catch(() => undefined);
          if (!after || !hasArrived(latest, fieldsOf(after))) throw new Unanswered(latest);
          answer = after;
        }
        const request = { before: now.tags, shown: shown(latest).tags };
        // Who may not see tags has none on the page.
        if (known === null || !isStillSeen(answer) || !differences({ ...request, after: answer.tags }).length)
          return { answer, sent: edits, known, tagChanges: [] };
        // The save is done. Without an answer, the page says what it can with the names that it knows.
        known = await newestTags(queries).catch(() => known);
        // Without any names, nobody can choose a tag on the page.
        const changes = known && compareTags({ ...request, after: answer.tags }, known, removesInboxTags);
        return { answer, sent: edits, known, tagChanges: changes ?? [] };
      }
    },
    onSuccess: async ({ answer, sent, known, tagChanges }, { then }) => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      setLost(undefined);
      const { draft: entries, typed: names } = current.current;
      const isSeen = isStillSeen(answer);
      // The page gets the answer a moment later. Until then, the entries are newer than its document.
      const next = refresh(entries, isSeen ? fieldsOf(answer) : { ...entries.stored, ...sent }, sent);
      // What the user has typed in the meantime was not in this save.
      const hasMore = isChanged(next) || Object.keys(names).length > 0;
      setDraft(next);
      if (!isSeen) {
        notify({ kind: 'good', text: text('saved-no-access') });
        const isEnd = isHere() && !hasMore;
        // The way back asks the server again. A page with entries that were not in this save asks now, and stays.
        queries.invalidateQueries({ queryKey, refetchType: isEnd ? 'none' : 'active' });
        if (!isEnd) return;
        forget();
        return onNoAccess();
      }
      // An answer that is still on its way can be older than this one.
      await queries.cancelQueries({ queryKey });
      queries.setQueryData(queryKey, answer);
      // What the user has typed in the meantime is still here, so the page stays.
      const isEnd = !!then && !hasMore;
      // The page itself says it, but not to a user who has left it.
      if (isHere() && !isEnd) return;
      const title = answer.title || text('untitled', { id: String(id) });
      const words = [text('saved-title', { title }), ...tagWords(tagChanges, known, text)];
      // The page does not say it anymore, so more than one line stays in the list of notices too.
      notify({ kind: 'good', text: words.join('\n') }, { isKept: words.length > 1 });
      if (!isHere()) return;
      forget();
      then?.();
    },
    onError: (error) => {
      if (error instanceof Unanswered) setLost(error.sent);
      if (error instanceof Stop && isHere()) seek(error.field);
    },
  });

  const { error } = save;
  /** A page that is about to go takes no entry, because nobody would save it or ask about it. */
  const enter = (change: () => void) => {
    if (isHere()) change();
  };
  const type = (name: keyof Fields, next: Typed | undefined) =>
    enter(() => setTyped(({ [name]: _before, ...others }) => (next ? { ...others, [name]: next } : others)));
  const open = openFields(draft, typed).filter((name) => !deleted.some((gone) => gone === name));
  const waiting = undecided(possible, tags);
  const leftTags = leftTagsOf(draft, tags);
  const inboxTags = inboxTagsOf(possible, tags);
  const changeTags = (next: (chosen: number[]) => number[]) =>
    setDraft((present) => edit(present, 'tags', next(shown(present).tags)));
  const stop = error instanceof Stop ? error.reason : undefined;
  const isUnanswered = error instanceof Unanswered;
  const canSave = isChanged(possible) || open.length > 0;
  const hasSentNothing = deleted.length > 0 && Object.keys(save.data?.sent ?? {}).length === 0;
  return {
    values: shown(draft),
    stored: draft.stored,
    conflicts: waiting,
    /** Tags that are left below a tag that the user has removed, and the two ways out. */
    leftTags: leftTags &&
      tags && {
        ...leftTags,
        keep: () => changeTags((chosen) => keepLeft(chosen, leftTags, tags)),
        remove: () => changeTags((chosen) => removeLeft(chosen, leftTags, tags)),
      },
    /** Tags that this save takes away with an inbox tag, because of the settings. */
    inboxTags,
    /** What the server did to the tags with the last save, beyond what the user wanted. */
    tagChanges: save.data?.tagChanges ?? [],
    typed,
    type,
    open,
    isChanged: hasChanges,
    /** Custom fields with an entry of the user that somebody has deleted. The entry stays, but nobody can save it. */
    deleted,
    canSave,
    isSaving: save.isPending,
    /**
     * After a save without an answer, the page can find out later that the server has everything. If there are
     * only entries that nobody can save, the save has sent nothing.
     */
    isSaved: ((save.isSuccess && !hasSentNothing) || (isUnanswered && !lost)) && !canSave,
    /** The server did not answer to the last save, and it does not have the changes until now. */
    isUnanswered: isUnanswered && !!lost,
    /** The last save has not sent everything, or nobody knows. The page says why. */
    hasFailed: save.isError && hasChanges,
    /** The reasons of the server, by the names of the fields. */
    reasons: error instanceof RequestError ? error.reasons : {},
    error: stop || isUnanswered ? undefined : error,
    /** Why the last save has sent nothing. It goes away when the user has done what was missing. */
    stop: (stop === 'open' ? open : waiting).length > 0 ? stop : undefined,
    /** Undefined takes a custom field away from the document, with what the user has typed there. */
    change: <Name extends keyof Fields>(name: Name, value: Fields[Name]) => {
      if (value === undefined) type(name, undefined);
      enter(() => setDraft((present) => edit(present, name, value)));
    },
    addTag: (tag: number) =>
      enter(() =>
        setDraft((present) =>
          edit(present, 'tags', [...shown(present).tags.filter((id) => id !== tag), tag]),
        ),
      ),
    keepOwn: <Name extends keyof Fields>(name: Name, seen: Fields[Name]) =>
      setDraft((present) => keepOwn(present, name, seen)),
    sought,
    seek,
    onFound: () => setSought(undefined),
    /**
     * For a page that leaves by itself. Without a save that had all entries, it needs a clear yes of the user
     * first.
     */
    forget,
    isHere,
    save: (then?: AfterSave) => {
      // After a save without an answer, a try without entries finds out what the server has.
      if (!(canSave || lost) || save.isPending) return;
      setSought(undefined);
      save.mutate({ entries: draft, open, lost, announced: inboxTags?.tags ?? [], ...(then && { then }) });
    },
    discard: () => {
      setSought(undefined);
      save.reset();
      setTyped({});
      setLost(undefined);
      setDraft(newDraft(draft.stored));
      queries.invalidateQueries({ queryKey });
    },
  };
}

export type DocumentFormState = ReturnType<typeof useDocumentForm>;

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { useLocation } from 'react-router';
import { type Document, RequestError } from '../api/client.ts';
import { customFieldsQuery, documentQuery, isStillSeen, tagsQuery } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { useIsHere } from '../parts/here.ts';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import {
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
  Unanswered,
} from './draft.ts';
import type { Names } from './names.ts';
import { keepForm, keptForm } from './open/entries.ts';
import { openDocument } from './open/list.ts';
import { beginSave, endSave } from './open/updates.ts';
import {
  type AllTyped,
  deletedOf,
  type Fields,
  fieldsOf,
  hasLostField,
  inboxTagsOf,
  leftTagsOf,
  mayLoseTags,
  openFields,
  rememberDocument,
  Stop,
  saveDocument,
  undecided,
} from './save-document.ts';
import { shownVersion } from './shown-version.ts';
import { keepLeft, removeLeft } from './tag-changes.ts';
import { tagWords } from './tag-words.ts';
import type { CustomFields } from './use-custom-fields.ts';

/** What happens after a save: nothing, the next document, or the way back to the list. */
export type AfterSave = () => void;

interface Saved {
  entries: Draft<Fields>;
  version: number;
  open: (keyof Fields)[];
  /** The changes of a save before, if the server did not answer to it. */
  lost: Draft<Fields> | undefined;
  /** The page has said that these tags go away with an inbox tag. */
  announced: readonly number[];
  then?: AfterSave;
}

interface Moves {
  mayChange: boolean;
  /** The own access is gone with a save. */
  onNoAccess: () => void;
  /** Shows the section of a field. The field then takes the focus. */
  onSeek: (field: keyof Fields) => void;
  /** The tags with a name, as in `Names`. */
  tags: Names['tag'];
  fields: CustomFields;
}

/** The states that the saves of this page have made. */
const ownStates = new Map<number, { modified: string; fields: string[] }>();

function noteOwnState(answer: Document | { id: number }, sent: Partial<Fields>): void {
  if ('modified' in answer)
    ownStates.set(answer.id, { modified: answer.modified, fields: Object.keys(sent) });
}

/** Whether the page shows something else now, and not because of its own save. A note is no such change. */
function isChangeOfOthers(before: Document, now: Document): boolean {
  if (now.modified === before.modified || now.modified === ownStates.get(now.id)?.modified) return false;
  const visible = (one: Document) => JSON.stringify([fieldsOf(one), one.versions[0]?.id]);
  return visible(before) !== visible(now);
}

/** Milliseconds. Nobody tells about another tree, so a page with a removed tag asks again after this time. */
const pauseOfTags = 30_000;

/** The entries of the user over a document, and the way to the server. */
export function useDocumentForm(document: Document, { onNoAccess, onSeek, tags, fields, mayChange }: Moves) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const removesInboxTags = usePreference('document_editing.remove_inbox_tags');
  const { id } = document;
  /** The user can come back to entries from before, also after a reload. */
  const version = shownVersion(document);
  const [kept] = useState(() => keptForm(id, fieldsOf(document), version));
  const [draft, setDraft] = useState<Draft<Fields>>(() => kept?.draft ?? newDraft(fieldsOf(document)));
  const [seen, setSeen] = useState(document);
  /** What the last save has sent, until it is known whether the server got it. */
  const [lost, setLost] = useState(kept?.lost);
  /** The time of a change by somebody else that the user has not answered to. */
  const [newer, setNewer] = useState(
    kept && kept.modified !== document.modified ? document.modified : undefined,
  );
  if (seen !== document) {
    // The document was loaded again, and somebody else may have changed it.
    setSeen(document);
    const answer = fieldsOf(document);
    const own = ownStates.get(id);
    if (own?.modified === document.modified && seen.modified !== document.modified) {
      // The reply can belong to an earlier visit. Keep later edits over the fields just saved.
      const sent = Object.fromEntries(
        own.fields.filter((key) => key in draft.edits).map((key) => [key, answer[key as keyof Fields]]),
      );
      setDraft(refresh(draft, answer, sent));
    } else setDraft(refreshAfter(draft, answer, lost));
    if (lost && hasArrived(lost, answer)) setLost(undefined);
    else if (isChangeOfOthers(seen, document)) setNewer(document.modified);
  }
  const [typed, setTyped] = useState<AllTyped>(kept?.typed ?? {});
  const current = useRef({ draft, typed });
  useLayoutEffect(() => {
    current.current = { draft, typed };
  });
  const hasChanges = isChanged(draft) || Object.keys(typed).length > 0;
  const deleted = deletedOf(draft, fields);
  /** The entries that can be saved. */
  const possible = leaveOut(draft, deleted);
  const isHere = useIsHere(`/documents/${id}`, true);
  // The entries stay when the user goes to another page, see `open/kept.ts`.
  const { modified } = seen;
  // A later visit to this document can have written new entries before this save returns.
  const written = useRef(openDocument(id)?.entries?.edits);
  const stillOurs = () => written.current === openDocument(id)?.entries?.edits;
  useLayoutEffect(() => {
    // On the first keystroke the page switches to the query for this file. Keep the editor mounted.
    if ('content' in draft.edits && openDocument(id)?.entries?.textVersion === undefined)
      queries.setQueryData(documentQuery(id, version).queryKey, document);
    keepForm(id, { draft, version, typed, lost }, newer ? '' : modified);
    written.current = openDocument(id)?.entries?.edits;
  }, [id, draft, version, typed, lost, newer, modified, document, queries]);
  const tellChange = useEffectEvent(() => {
    setNewer(undefined);
    if (version === (document.versions[0]?.id ?? id))
      notify({ kind: 'info', text: text('document-changed') });
  });
  // Without entries, the page shows the new state already, and only has to say so.
  useEffect(() => {
    if (newer !== undefined && !hasChanges) tellChange();
  }, [newer, hasChanges]);
  /** The field that a save has stopped at. It waits for the focus. */
  const { key } = useLocation();
  const [request, setRequest] = useState<{ field: keyof Fields; from: string }>();
  const seek = (field: keyof Fields) => {
    // The old section can still show the same field while the router changes sections.
    // Let only a new location consume the focus request, even on a repeated save.
    setRequest({ field, from: key });
    onSeek(field);
  };

  // The user can then read before the save what goes away.
  useQuery({
    ...tagsQuery,
    enabled: !!tags && isChanged(draft) && mayLoseTags(draft, tags, removesInboxTags),
    staleTime: 0,
    refetchInterval: pauseOfTags,
  });

  const mayBeDeleted = hasLostField(possible);
  useEffect(() => {
    if (mayBeDeleted) queries.invalidateQueries({ queryKey: customFieldsQuery.queryKey });
  }, [mayBeDeleted, queries]);

  const { queryKey } = documentQuery(id);
  const save = useMutation({
    onMutate: () => beginSave(id),
    onSettled: () => endSave(id),
    mutationFn: ({ entries, version, open, lost, announced }: Saved) =>
      saveDocument(id, queries, {
        entries,
        version,
        open,
        lost,
        announced,
        tags,
        fields,
        removesInboxTags,
        // The page goes the same step. It shows another value at its field, and its merged lists are the ones
        // that are sent now. It goes at once, because the next answer can be faster than a later render. The
        // changes of somebody else would then look like entries of the user.
        onNewer: (now) => flushSync(() => setDraft((present) => refreshAfter(present, now, lost))),
      }),
    onSuccess: async ({ answer, sent, known, tagChanges, skippedInbox }, { then, version: savedVersion }) => {
      if (skippedInbox) notify({ kind: 'info', text: text('inbox-skipped') }, { isKept: true });
      queries.invalidateQueries({ queryKey: ['documents'] });
      setLost(undefined);
      setNewer(undefined);
      noteOwnState(answer, sent);
      const { draft: entries, typed: names } = current.current;
      const isSeen = isStillSeen(answer);
      // The page gets the answer a moment later. Until then, the entries are newer than its document.
      const next = refresh(entries, isSeen ? fieldsOf(answer) : { ...entries.stored, ...sent }, sent);
      // What the user has typed in the meantime was not in this save.
      const hasMore = isChanged(next) || Object.keys(names).length > 0;
      setDraft(next);
      // The user can have gone to another page meanwhile. Then nothing else takes the entries back.
      if (!isHere()) {
        const modified = isSeen ? answer.modified : document.modified;
        if (stillOurs()) keepForm(id, { draft: next, version, typed: names, lost: undefined }, modified);
        else if (isSeen && (openDocument(id)?.entries?.textVersion ?? version) === version) {
          const later = keptForm(id, fieldsOf(document), version);
          if (later)
            keepForm(id, { ...later, draft: refresh(later.draft, fieldsOf(answer), sent) }, modified);
        }
      }
      if (!isSeen) {
        notify({ kind: 'good', text: text('saved-no-access') });
        // A successful field update says nothing about an unfinished note.
        const isEnd = isHere() && !hasMore && !openDocument(id)?.entries?.note;
        // The way back asks the server again. A page with entries that were not in this save asks now, and stays.
        queries.invalidateQueries({ queryKey, refetchType: isEnd ? 'none' : 'active' });
        return isEnd ? onNoAccess() : undefined;
      }
      // An answer that is still on its way can be older than this one.
      await queries.cancelQueries({ queryKey });
      rememberDocument(queries, answer, savedVersion);
      // What the user has typed in the meantime is still here, so the page stays.
      const isEnd = !!then && !hasMore;
      // The page itself says it, but not to a user who has left it.
      if (isHere() && !isEnd) return;
      const title = answer.title || text('untitled', { id: String(id) });
      const words = [text('saved-title', { title }), ...tagWords(tagChanges, known, text)];
      // The page does not say it anymore, so more than one line stays in the list of notices too.
      notify({ kind: 'good', text: words.join('\n') }, { isKept: words.length > 1 });
      if (isHere()) then?.();
    },
    onError: (error) => {
      const { draft, typed } = current.current;
      if (error instanceof Unanswered) setLost(error.sent);
      if (isHere()) return error instanceof Stop ? seek(error.field) : undefined;
      const lost = error instanceof Unanswered ? (error.sent as Draft<Fields>) : undefined;
      if (lost && stillOurs()) keepForm(id, { draft, version, typed, lost }, document.modified);
      const title = document.title || text('untitled', { id: String(id) });
      const link = { to: `/documents/${id}`, text: text('open-document', { title }) };
      notify({ kind: 'alarm', text: text('open-not-saved', { title }), link });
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
  const inboxTags = inboxTagsOf(possible, tags, removesInboxTags);
  const changeTags = (next: (chosen: number[]) => number[]) =>
    setDraft((present) => edit(present, 'tags', next(shown(present).tags)));
  const stop = error instanceof Stop ? error.reason : undefined;
  const isUnanswered = error instanceof Unanswered;
  const canSave = isChanged(possible) || open.length > 0;
  const hasSentNothing = deleted.length > 0 && Object.keys(save.data?.sent ?? {}).length === 0;
  return {
    values: shown(draft),
    stored: draft.stored,
    conflicts: mayChange ? waiting : [],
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
    sought: request?.from === key ? undefined : request?.field,
    seek,
    onFound: () => setRequest(undefined),
    isHere,
    /** The time of a change that did not come from this page, as long as the user has entries over it. */
    newer: hasChanges ? newer : undefined,
    save: (then?: AfterSave) => {
      // After a save without an answer, a try without entries finds out what the server has.
      if (!mayChange || !(canSave || lost) || save.isPending) return;
      setRequest(undefined);
      save.mutate({
        entries: draft,
        // The user can start correcting this file while a title save is waiting for its first answer.
        version,
        open,
        lost,
        announced: inboxTags?.tags ?? [],
        ...(then && { then }),
      });
    },
    hasTextChanges: 'content' in draft.edits || !!(lost && 'content' in lost.edits),
    discardText: () => {
      save.reset();
      setDraft((present) => leaveOut(present, ['content']));
      if (lost) {
        const rest = leaveOut(lost, ['content']);
        setLost(isChanged(rest) ? rest : undefined);
      }
    },
    discard: () => {
      setRequest(undefined);
      save.reset();
      setTyped({});
      setLost(undefined);
      setNewer(undefined);
      setDraft(newDraft(draft.stored));
      queries.invalidateQueries({ queryKey });
    },
  };
}

export type DocumentFormState = ReturnType<typeof useDocumentForm>;

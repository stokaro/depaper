import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery, withAccess } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { useIsHere } from '../parts/here.ts';
import { isUnclear, type Unclear } from '../parts/unclear.ts';
import { useUnsaved } from '../parts/unsaved.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { atCustomFields, type CustomEntries, entriesOf, isCustomKey, listWith } from './custom-fields.ts';
import { conflicts, type Draft, edit, isChanged, keepOwn, newDraft, refresh, shown } from './draft.ts';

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

/** The newest version is the one that the page shows. */
const shownVersion = ({ id, versions }: Document): number =>
  versions.reduce((newest, version) => Math.max(newest, version.id), id);

/** What happens after a save: nothing, the next document, or the way back to the list. */
export type AfterSave = () => void;

interface Saved {
  entries: Draft<Fields>;
  open: (keyof Fields)[];
  then?: AfterSave;
}

interface Moves {
  /** The own access is gone with a save. */
  onNoAccess: () => void;
  /** Shows the section of a field. The field then takes the focus. */
  onSeek: (field: keyof Fields) => void;
  /** Whether the page has the name of a tag. */
  knowsTag: (id: number) => boolean;
}

/** So often a save begins again because somebody else was faster. */
const mostTries = 5;

/** The body of the request for these changes of the newest state of the document. */
function requestOf(now: Document, edits: Partial<Fields>, knowsTag: Moves['knowsTag']) {
  const own = Object.fromEntries(Object.entries(edits).filter(([name]) => !isCustomKey(name)));
  const { tags } = edits;
  // A list never takes a tag away that this user cannot see. The user has confirmed these ones.
  const hidden = tags ? now.tags.filter((id) => !tags.includes(id) && !knowsTag(id)) : [];
  const custom_fields = listWith(now.custom_fields, edits);
  return {
    ...(own as Partial<Omit<OwnFields, 'created'>> & { created?: string }),
    ...(custom_fields && { custom_fields }),
    ...(hidden.length > 0 && { remove_tags: hidden }),
  };
}

/** The entries of the user over a document, and the way to the server. */
export function useDocumentForm(document: Document, { onNoAccess, onSeek, knowsTag }: Moves) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const removesInboxTags = usePreference('document_editing.remove_inbox_tags');
  const { id } = document;
  const [draft, setDraft] = useState<Draft<Fields>>(() => newDraft(fieldsOf(document)));
  const [seen, setSeen] = useState(document);
  if (seen !== document) {
    // The document was loaded again, and somebody else may have changed it.
    setSeen(document);
    setDraft(refresh(draft, fieldsOf(document)));
  }
  const [typed, setTyped] = useState<AllTyped>({});
  const current = useRef({ draft, typed });
  useEffect(() => {
    current.current = { draft, typed };
  });
  const hasTyped = Object.keys(typed).length > 0;
  const hasChanges = isChanged(draft) || hasTyped;
  const path = `/documents/${id}`;
  const forget = useUnsaved(hasChanges, path);
  const isHere = useIsHere(path, true);
  /** The field that a save has stopped at. It waits for the focus. */
  const [sought, setSought] = useState<keyof Fields>();
  const seek = (field: keyof Fields) => {
    setSought(field);
    onSeek(field);
  };

  const { queryKey } = documentQuery(id);
  const save = useMutation({
    mutationFn: async ({ entries, open }: Saved) => {
      stopAt('open', open);
      // The value of somebody else can be in a section that the user does not see. Only a decision counts.
      stopAt('conflict', conflicts(entries));
      let latest = entries;
      for (let tries = 1; ; tries += 1) {
        // Somebody else may have saved a moment ago. If it is the same field, the user decides first.
        // This asks directly: a shared query starts again whenever the server comes back.
        const now = body(
          await api.GET('/api/documents/{id}/', { params: { path: { id }, query: withAccess } }),
        );
        latest = refresh(latest, fieldsOf(now));
        // The page goes the same step. It shows another value at its field, and its merged lists are the ones
        // that are sent now.
        queries.setQueryData(queryKey, now);
        stopAt('conflict', conflicts(latest));
        const { edits } = latest;
        if (!isChanged(latest)) return { answer: now, sent: edits };
        const json = requestOf(now, edits, knowsTag);
        const query = { ...withAccess, version: shownVersion(now), unchanged_since: now.modified };
        const saved = await api.PATCH('/api/documents/{id}/', {
          params: { path: { id }, query },
          body: { ...json, ...(removesInboxTags && { remove_inbox_tags: true }) },
        });
        // Somebody has saved between the two requests. The next round has the new state.
        if (saved.response.status === 409 && tries < mostTries) continue;
        const error = atCustomFields(saved.error, json.custom_fields);
        return { answer: body({ ...saved, error }), sent: edits };
      }
    },
    onSuccess: async ({ answer, sent }, { then }) => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      if (!('title' in answer)) {
        notify({ kind: 'good', text: text('saved-no-access') });
        if (!isHere()) return;
        forget();
        return onNoAccess();
      }
      // The page gets the answer a moment later. Until then, the entries are newer than its document.
      const next = refresh(current.current.draft, fieldsOf(answer), sent);
      setDraft(next);
      // An answer that is still on its way can be older than this one.
      await queries.cancelQueries({ queryKey });
      queries.setQueryData(queryKey, answer);
      // What the user has typed in the meantime is still here, so the page stays.
      const isEnd = !!then && !isChanged(next) && Object.keys(current.current.typed).length === 0;
      // The page itself says it, but not to a user who has left it.
      if (isHere() && !isEnd) return;
      notify({
        kind: 'good',
        text: text('saved-title', { title: answer.title || text('untitled', { id: String(id) }) }),
      });
      if (!isHere()) return;
      forget();
      then?.();
    },
    onError: (error) => {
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
  const open = openFields(draft, typed);
  const stop = error instanceof Stop ? error.reason : undefined;
  return {
    values: shown(draft),
    stored: draft.stored,
    conflicts: conflicts(draft),
    typed,
    type,
    open,
    isChanged: hasChanges,
    isSaving: save.isPending,
    isSaved: save.isSuccess && !hasChanges,
    /** The reasons of the server, by the names of the fields. */
    reasons: error instanceof RequestError ? error.reasons : {},
    error: stop ? undefined : error,
    /** Why the last save has sent nothing. It goes away when the user has done what was missing. */
    stop: (stop === 'open' ? open : conflicts(draft)).length > 0 ? stop : undefined,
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
    /** For a page that leaves although there are entries, because the document is gone. */
    forget,
    isHere,
    save: (then?: AfterSave) => {
      if (!hasChanges || save.isPending) return;
      setSought(undefined);
      save.mutate({ entries: draft, open, ...(then && { then }) });
    },
    discard: () => {
      setSought(undefined);
      save.reset();
      setTyped({});
      setDraft(newDraft(draft.stored));
      queries.invalidateQueries({ queryKey });
    },
  };
}

export type DocumentFormState = ReturnType<typeof useDocumentForm>;

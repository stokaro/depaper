import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { useIsHere } from '../parts/here.ts';
import { useUnsaved } from '../parts/unsaved.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { conflicts, type Draft, edit, isChanged, keepOwn, newDraft, refresh, shown } from './draft.ts';

export type Fields = Pick<
  Document,
  | 'title'
  | 'archive_serial_number'
  | 'created'
  | 'correspondent'
  | 'document_type'
  | 'storage_path'
  | 'tags'
  | 'content'
>;

const fieldsOf = (document: Document): Fields => ({
  title: document.title,
  archive_serial_number: document.archive_serial_number,
  created: document.created,
  correspondent: document.correspondent,
  document_type: document.document_type,
  storage_path: document.storage_path,
  tags: document.tags,
  content: document.content,
});

/** Somebody else has saved a field that the user has changed, and the user has not decided. Nothing was sent. */
class Conflict extends Error {
  readonly field: keyof Fields;

  constructor(field: keyof Fields) {
    super(`somebody else has changed: ${field}`);
    this.field = field;
  }
}

function stopAtConflict(draft: Draft<Fields>): void {
  const [field] = conflicts(draft);
  if (field) throw new Conflict(field);
}

/** The newest version is the one that the page shows. */
const shownVersion = ({ id, versions }: Document): number =>
  versions.reduce((newest, version) => Math.max(newest, version.id), id);

/** What happens after a save: nothing, the next document, or the way back to the list. */
export type AfterSave = () => void;

interface Moves {
  /** The own access is gone with a save. */
  onNoAccess: () => void;
  /** Shows the section of a field. The field then takes the focus. */
  onSeek: (field: keyof Fields) => void;
}

/** The entries of the user over a document, and the way to the server. */
export function useDocumentForm(document: Document, { onNoAccess, onSeek }: Moves) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const removesInboxTags = usePreference('document_editing.remove_inbox_tags');
  const { id } = document;
  const [draft, setDraft] = useState<Draft<Fields>>(() => newDraft(fieldsOf(document)));
  const [loaded, setLoaded] = useState(document);
  if (loaded !== document) {
    // The document was loaded again, and somebody else may have changed it.
    setLoaded(document);
    setDraft(refresh(draft, fieldsOf(document)));
  }
  const current = useRef(draft);
  useEffect(() => {
    current.current = draft;
  });
  const hasChanges = isChanged(draft);
  const path = `/documents/${id}`;
  const forget = useUnsaved(hasChanges, path);
  const isHere = useIsHere(path, true);
  /** The field with a conflict that waits for the focus. */
  const [sought, setSought] = useState<keyof Fields>();
  const seek = (field: keyof Fields) => {
    setSought(field);
    onSeek(field);
  };

  const { queryKey } = documentQuery(id);
  const save = useMutation({
    mutationFn: async ({ entries }: { entries: Draft<Fields>; then?: AfterSave }) => {
      // The value of somebody else can be in a section that the user does not see. Only a decision counts.
      stopAtConflict(entries);
      // Somebody else may have saved a moment ago. If it is the same field, the user decides first.
      // This asks directly: a shared query starts again whenever the server comes back.
      const now = body(await api.GET('/api/documents/{id}/', { params: { path: { id } } }));
      const latest = refresh(entries, fieldsOf(now));
      // The page shows the other value at its field.
      if (conflicts(latest).length > 0) queries.setQueryData(queryKey, now);
      stopAtConflict(latest);
      const { edits } = latest;
      if (!isChanged(latest)) return { answer: now, sent: edits };
      const params = { path: { id }, query: { version: shownVersion(now) } };
      const json = { ...edits, ...(removesInboxTags && { remove_inbox_tags: true }) };
      return { answer: body(await api.PATCH('/api/documents/{id}/', { params, body: json })), sent: edits };
    },
    onSuccess: async ({ answer, sent }, { then }) => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      if (!('title' in answer)) {
        notify({ kind: 'good', text: text('saved-no-access') });
        if (!isHere.current) return;
        forget();
        return onNoAccess();
      }
      const next = refresh(current.current, fieldsOf(answer), sent);
      setLoaded(answer);
      setDraft(next);
      // An answer that is still on its way can be older than this one.
      await queries.cancelQueries({ queryKey });
      queries.setQueryData(queryKey, answer);
      // What the user has typed in the meantime is still here, so the page stays.
      const isEnd = !!then && !isChanged(next);
      // The page itself says it, but not to a user who has left it.
      if (isHere.current && !isEnd) return;
      notify({
        kind: 'good',
        text: text('saved-title', { title: answer.title || text('untitled', { id: String(id) }) }),
      });
      if (!isHere.current) return;
      forget();
      then?.();
    },
    onError: (error) => {
      if (error instanceof Conflict && isHere.current) seek(error.field);
    },
  });

  const { error } = save;
  return {
    values: shown(draft),
    stored: draft.stored,
    conflicts: conflicts(draft),
    isChanged: hasChanges,
    isSaving: save.isPending,
    isSaved: save.isSuccess && !hasChanges,
    /** The reasons of the server, by the names of the fields. */
    reasons: error instanceof RequestError ? error.reasons : {},
    error: error instanceof Conflict ? undefined : error,
    hasConflict: error instanceof Conflict && conflicts(draft).length > 0,
    change: <Name extends keyof Fields>(name: Name, value: Fields[Name]) =>
      setDraft((present) => edit(present, name, value)),
    addTag: (tag: number) =>
      setDraft((present) => edit(present, 'tags', [...shown(present).tags.filter((id) => id !== tag), tag])),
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
      save.mutate({ entries: draft, ...(then && { then }) });
    },
    discard: () => {
      setSought(undefined);
      save.reset();
      setDraft(newDraft(draft.stored));
      queries.invalidateQueries({ queryKey });
    },
  };
}

export type DocumentFormState = ReturnType<typeof useDocumentForm>;

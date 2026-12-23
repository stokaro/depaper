import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { forgetUnsaved, useUnsaved } from '../parts/unsaved.tsx';
import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { conflicts, type Draft, edit, isChanged, newDraft, refresh, shown } from './draft.ts';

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

/** Somebody else has saved a field that the user has changed. Nothing was sent. */
class Conflict extends Error {}

/** The newest version is the one that the page shows. */
const shownVersion = ({ id, versions }: Document): number =>
  versions.reduce((newest, version) => Math.max(newest, version.id), id);

/** What happens after a save: nothing, the next document, or the way back to the list. */
export type AfterSave = () => void;

/** The entries of the user over a document, and the way to the server. */
export function useDocumentForm(document: Document, onNoAccess: () => void) {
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
  useUnsaved(hasChanges, `/documents/${id}`);

  const { queryKey } = documentQuery(id);
  const save = useMutation({
    mutationFn: async ({ changes, seen }: { changes: Partial<Fields>; seen: Fields; then?: AfterSave }) => {
      // Somebody else may have saved a moment ago. If it is the same field, the user decides first.
      // This asks directly: a shared query starts again whenever the server comes back.
      const now = body(await api.GET('/api/documents/{id}/', { params: { path: { id } } }));
      const latest = refresh({ stored: seen, edits: changes, bases: seen }, fieldsOf(now));
      if (conflicts(latest).length > 0) {
        // The page shows the other value at its field.
        queries.setQueryData(queryKey, now);
        throw new Conflict();
      }
      const { edits } = latest;
      if (!isChanged(latest)) return { answer: now, sent: edits };
      const params = { path: { id }, query: { version: shownVersion(now) } };
      const json = { ...edits, ...(removesInboxTags && { remove_inbox_tags: true }) };
      return { answer: body(await api.PATCH('/api/documents/{id}/', { params, body: json })), sent: edits };
    },
    onSuccess: async ({ answer, sent }, { then }) => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      if (!('title' in answer)) {
        // The own access is gone with this save.
        forgetUnsaved();
        notify({ kind: 'good', text: text('saved-no-access') });
        return onNoAccess();
      }
      const next = refresh(current.current, fieldsOf(answer), sent);
      setLoaded(answer);
      setDraft(next);
      // An answer that is still on its way can be older than this one.
      await queries.cancelQueries({ queryKey });
      queries.setQueryData(queryKey, answer);
      // What the user has typed in the meantime is still here, so the page stays.
      if (!then || isChanged(next)) return;
      forgetUnsaved();
      notify({
        kind: 'good',
        text: text('saved-title', { title: answer.title || text('untitled', { id: String(id) }) }),
      });
      then();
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
    save: (then?: AfterSave) => {
      if (!hasChanges || save.isPending) return;
      save.mutate({ changes: draft.edits, seen: draft.stored, ...(then && { then }) });
    },
    discard: () => {
      save.reset();
      setDraft(newDraft(draft.stored));
      queries.invalidateQueries({ queryKey });
    },
  };
}

export type DocumentFormState = ReturnType<typeof useDocumentForm>;

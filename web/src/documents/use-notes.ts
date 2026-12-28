import { useIsMutating, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery, myselfQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import { hasPosted, keepNote, keptNote, newestNote } from './open/entries.ts';
import { subscribeToOpen } from './open/kept.ts';
import { openDocument } from './open/list.ts';

export type Note = Document['notes'][number];

/**
 * The notes of a document and the one that the user writes. The page of the document keeps this, so that a text
 * stays while the user looks at another section.
 */
export function useNotes(document: Document) {
  const { id, notes } = document;
  const myself = useMyself();
  const isOn = usePreference('notes_enabled');
  const queries = useQueryClient();
  // A second visit while a request is away sees the same text and the same pending request.
  const [spaces, setSpaces] = useState('');
  const draft = useSyncExternalStore(subscribeToOpen, () => keptNote(id)) || spaces;
  const lost = useSyncExternalStore(subscribeToOpen, () => openDocument(id)?.entries?.noteAfter);
  const isAdding = useIsMutating({ mutationKey: ['add-note', id] }) > 0;
  const setDraft = (value: string) => {
    setSpaces(value.trim() ? '' : value);
    keepNote(id, value, document.modified);
  };
  useLayoutEffect(() => {
    if (lost !== undefined && hasPosted(document, myself.user.id)) keepNote(id, '', document.modified);
  }, [lost, document, myself.user.id, id]);

  /** `isPending` comes with the next drawing. Until then, a second press must not send the note again. */
  const isSending = useRef(false);
  useLayoutEffect(() => {
    if (!draft.trim()) isSending.current = false;
  }, [draft]);

  /** Shows the new list at once. The document itself has changed too, and so have the lists. */
  const take = (next: Note[]) => {
    const { queryKey } = documentQuery(id);
    // An answer from before the change must not come after it.
    void queries.cancelQueries({ queryKey }).then(() => {
      queries.setQueryData(queryKey, (known) => known && { ...known, notes: next });
      return load();
    });
  };
  const load = () =>
    Promise.all([
      queries.invalidateQueries({ queryKey: documentQuery(id).queryKey }),
      queries.invalidateQueries({ queryKey: ['documents'] }),
    ]);

  const add = useMutation({
    mutationKey: ['add-note', id],
    mutationFn: async (note: string) => {
      const params = { path: { id } };
      return body(
        await api.POST('/api/documents/{id}/notes/', { params, body: { note, format: 'markdown' } }),
      );
    },
    onMutate: (note) => keepNote(id, note, document.modified),
    onSuccess: (next, sent) => {
      // A late answer may arrive after the author has left this document.
      if (keptNote(id) === sent) keepNote(id, '', document.modified);
      take(next);
    },
    onError: (error, note) => {
      isSending.current = false;
      if (keptNote(id) === note && (!(error instanceof RequestError) || error.kind === 'away'))
        keepNote(id, note, document.modified, newestNote(document));
      void load();
    },
  });

  const mayChange = document.user_access?.change === true;
  const mayAdd = mayChange && may(myself, 'add_note');
  const hasDraft = draft.trim() !== '';
  // Loading the page again would lose the text. So whoever waits for the right looks for it in each visit.
  useQuery({ ...myselfQuery, staleTime: 0, enabled: hasDraft && !mayAdd });
  return {
    /** The user can have switched the notes off, or may not see them. */
    isShown: isOn && may(myself, 'view_note'),
    mayAdd,
    mayDelete: mayChange && may(myself, 'delete_note'),
    notes,
    draft,
    setDraft,
    /** A text that is no note yet. */
    hasDraft,
    add: () => {
      if (!draft.trim() || isAdding || isSending.current) return;
      isSending.current = true;
      add.mutate(draft);
    },
    isAdding,
    isUnanswered: lost !== undefined,
    error: add.error instanceof RequestError && add.error.kind !== 'away' ? add.error : undefined,
    take,
    load,
  };
}

export type Notes = ReturnType<typeof useNotes>;

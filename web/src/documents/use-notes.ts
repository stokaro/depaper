import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useLayoutEffect, useRef, useState } from 'react';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery, myselfQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';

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
  const [draft, setDraft] = useState('');
  /** A note whose request got no answer. The server can have it or not. */
  const [lost, setLost] = useState<{ note: string; newest: number }>();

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
    mutationFn: async (note: string) => {
      const params = { path: { id } };
      return body(
        await api.POST('/api/documents/{id}/notes/', { params, body: { note, format: 'markdown' } }),
      );
    },
    onMutate: () => setLost(undefined),
    onSuccess: (next) => {
      setDraft('');
      take(next);
    },
    onError: (error, note) => {
      isSending.current = false;
      if (!(error instanceof RequestError) || error.kind === 'away')
        setLost({ note: note.trim(), newest: Math.max(0, ...notes.map((one) => one.id)) });
      void load();
    },
  });

  // The next answer of the server says whether it has the note.
  const hasArrived = (one: Note) =>
    one.id > (lost?.newest ?? 0) && one.note === lost?.note && one.user?.id === myself.user.id;
  if (lost && notes.some(hasArrived)) {
    setLost(undefined);
    if (draft.trim() === lost.note) setDraft('');
  }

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
    /** What is typed is lost if the user leaves. */
    hasDraft,
    add: () => {
      if (!draft.trim() || add.isPending || isSending.current) return;
      isSending.current = true;
      add.mutate(draft);
    },
    isAdding: add.isPending,
    isUnanswered: !!lost,
    error: add.error instanceof RequestError && add.error.kind !== 'away' ? add.error : undefined,
    take,
    load,
  };
}

export type Notes = ReturnType<typeof useNotes>;

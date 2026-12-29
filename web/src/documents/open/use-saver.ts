import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useEffectEvent } from 'react';
import { useNavigate } from 'react-router';
import { api, body, RequestError } from '../../api/client.ts';
import { customFieldsQuery, documentQuery, isStillSeen, tagsQuery } from '../../api/queries.ts';
import { notify } from '../../notices/store.ts';
import { may } from '../../pages/table.ts';
import { useFailureText } from '../../parts/message.tsx';
import { useApp, useMyself, usePreference } from '../../start/app.tsx';
import { isChanged, newDraft, Unanswered } from '../draft.ts';
import {
  deletedOf,
  fieldsOf,
  openFields,
  rememberDocument,
  Stop,
  saveDocument,
  sectionOf,
} from '../save-document.ts';
import { shownVersion } from '../shown-version.ts';
import { hasPosted, keepForm, keepNote, keptForm, newestNote } from './entries.ts';
import { hasUnboundText } from './kept.ts';
import { openDocument } from './list.ts';
import { setSaver } from './save-kept.ts';

/** Gives the open documents their way to the server. The frame has this once. */
export function useSaver(): void {
  const queries = useQueryClient();
  const navigate = useNavigate();
  const { language } = useApp();
  const myself = useMyself();
  const failureText = useFailureText();
  const removesInboxTags = usePreference('document_editing.remove_inbox_tags');

  const saveFields = async (id: number): Promise<void> => {
    const entries = openDocument(id)?.entries;
    if (hasUnboundText(entries)) throw new Stop('content', 'open');
    const version = entries?.textVersion;
    const document = await queries.fetchQuery({ ...documentQuery(id, version), staleTime: 0 });
    const kept = keptForm(id, fieldsOf(document), version ?? shownVersion(document));
    if (!kept) return;
    const { draft, typed, lost } = kept;
    const tags = may(myself, 'view_tag') ? await queries.fetchQuery(tagsQuery) : null;
    const fields = may(myself, 'view_customfield') ? await queries.fetchQuery(customFieldsQuery) : null;
    const deleted = deletedOf(draft, fields);
    const open = openFields(draft, typed).filter((name) => !deleted.some((gone) => gone === name));
    if (!isChanged(draft) && !open.length && !lost) return;
    try {
      const order = {
        closing: true,
        version,
        entries: draft,
        open,
        lost,
        tags,
        fields,
        removesInboxTags,
        onNewer: () => {},
      };
      // The user cannot read here that a tag takes others with it. So the save stops then, and the page says it.
      const { answer, skippedInbox } = await saveDocument(id, queries, { ...order, announced: [] });
      if (skippedInbox)
        notify({ kind: 'info', text: language.current().text('inbox-skipped') }, { isKept: true });
      if (isStillSeen(answer)) rememberDocument(queries, answer, version);
    } catch (error) {
      if (error instanceof Unanswered)
        keepForm(
          id,
          { draft, version: kept.version, typed, lost: error.sent as typeof draft },
          document.modified,
        );
      throw error;
    }
    // The note can still fail.
    keepForm(
      id,
      { draft: newDraft(draft.stored), version: kept.version, typed: {}, lost: undefined },
      document.modified,
    );
  };

  const saveNote = async (id: number): Promise<void> => {
    const note = openDocument(id)?.entries?.note;
    if (!note) return;
    if (queries.isMutating({ mutationKey: ['add-note', id] })) throw new Error('Already sending this note');
    const read = () => queries.fetchQuery({ ...documentQuery(id), staleTime: 0 });
    const before = await read();
    if (hasPosted(before, myself.user.id)) return;
    const params = { path: { id } };
    try {
      body(await api.POST('/api/documents/{id}/notes/', { params, body: { note, format: 'markdown' } }));
    } catch (error) {
      if (error instanceof RequestError && error.kind !== 'away') throw error;
      // Do not offer a second copy of a note that has reached the server.
      if (openDocument(id)?.entries?.note !== note) throw error;
      keepNote(id, note, before.modified, newestNote(before));
      if (!hasPosted(await read(), myself.user.id)) throw error;
    }
  };

  const save = useEffectEvent(async (id: number): Promise<boolean> => {
    const title = openDocument(id)?.title ?? '';
    const { text } = language.current();
    try {
      await saveFields(id);
      await saveNote(id);
      void queries.invalidateQueries({ queryKey: ['documents'] });
      notify({ kind: 'good', text: text('saved-title', { title }) });
      return true;
    } catch (error) {
      notify({
        kind: 'alarm',
        text: text('open-not-saved', { title }),
        ...(error instanceof RequestError && { details: failureText(error) }),
      });
      // The page shows the field that needs the user.
      void navigate(`/documents/${id}/${error instanceof Stop ? sectionOf(error.field) : 'details'}`);
      return false;
    }
  });
  useEffect(() => {
    setSaver((id) => save(id));
    return () => setSaver(undefined);
  }, []);
}

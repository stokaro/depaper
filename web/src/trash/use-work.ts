import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';
import { api, body, RequestError } from '../api/client.ts';
import { type TrashEntry, trash } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { useFailureText } from '../parts/message.tsx';
import { useApp } from '../start/app.tsx';
import { currentWork, endWork, runWork, subscribeToWork, type TrashAction, type TrashWork } from './work.ts';

/** What the user has chosen, or what a question was about. */
export interface Order {
  action: TrashAction;
  ids: readonly number[];
  /** For one entry. The notice names it. */
  entry?: TrashEntry | undefined;
}

/** These failures leave open whether the server has done it. */
const leavesOpen = (error: unknown) =>
  !(error instanceof RequestError) || error.kind === 'away' || error.kind === 'broken';

/**
 * Restores or removes entries of the trash. The notices say only what the server has confirmed. Everything
 * here goes on when the user leaves the page.
 */
export function useTrashWork(): { work: TrashWork | undefined; start: (order: Order) => void } {
  const { language } = useApp();
  const queries = useQueryClient();
  const failureText = useFailureText();
  const work = useSyncExternalStore(subscribeToWork, currentWork);
  const { mutate } = useMutation({
    mutationFn: ({ action, ids }: Order) =>
      runWork(action, ids, async (_, documents) => {
        const answer = await api.POST('/api/trash/', { body: { action, documents } });
        return body(answer).doc_ids;
      }),
    onSuccess: (_, { action, entry }) => {
      const { text } = language.current();
      const { done = 0, total = 0 } = currentWork() ?? {};
      if (action === 'empty' && done < total) {
        notify({ kind: 'info', text: text('trash-less-deleted', { done, total }) }, { isKept: true });
        return;
      }
      if (!entry) {
        const message = action === 'restore' ? 'trash-restored-many' : 'trash-deleted-many';
        notify({ kind: 'good', text: text(message, { count: done }) }, { isKept: true });
        return;
      }
      const title = entry.title || text('untitled', { id: String(entry.root_document ?? entry.id) });
      const isVersion = entry.root_document !== null;
      if (action === 'empty') {
        const message = isVersion ? 'trash-deleted-version' : 'trash-deleted';
        notify({ kind: 'good', text: text(message, { title }) }, { isKept: true });
        return;
      }
      notify(
        {
          kind: 'good',
          text: text(isVersion ? 'trash-restored-version' : 'trash-restored', { title }),
          link: {
            to: `/documents/${entry.root_document ?? entry.id}/details`,
            text: text('open-document', { title }),
          },
        },
        { isKept: true },
      );
    },
    onError: (error, { action }) => {
      const { text } = language.current();
      const { done = 0, total = 0 } = currentWork() ?? {};
      const say = (message: string, details?: string) => notify({ kind: 'alarm', text: message, details });
      if (leavesOpen(error)) {
        return say(
          action === 'restore' ? text('trash-restore-open') : text('trash-delete-open', { done, total }),
          failureText(error),
        );
      }
      // The server does nothing if one of the entries is not in the trash anymore.
      const isRefused = error instanceof RequestError && error.kind === 'refused';
      if (isRefused) {
        return say(
          action === 'restore'
            ? text('trash-restore-changed')
            : text('trash-delete-changed', { done, total }),
        );
      }
      say(
        action === 'restore' ? text('trash-restore-failed') : text('trash-delete-failed', { done, total }),
        failureText(error),
      );
    },
    // The buttons wait for the new list, so nobody presses on a row that is on its way out.
    onSettled: async () => {
      for (const key of ['documents', 'documents-state', 'document']) {
        void queries.invalidateQueries({ queryKey: [key] });
      }
      await queries.invalidateQueries({ queryKey: [trash] });
      endWork();
    },
  });
  return { work, start: (order) => !currentWork() && mutate(order) };
}

import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';
import { api, body, RequestError } from '../api/client.ts';
import { type TrashEntry, trash } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { useFailureText } from '../parts/message.tsx';
import { useApp } from '../start/app.tsx';
import { restore } from './undo.ts';
import {
  beginWork,
  currentWork,
  endWork,
  runWork,
  subscribeToWork,
  type TrashAction,
  type TrashWork,
} from './work.ts';

/** What the user has chosen, or what a question was about. */
export interface Order {
  action: TrashAction;
  ids: readonly number[];
  /** How many of them are single versions of a document that stays. */
  versions: number;
  /** For one entry. The notice names it. */
  entry?: TrashEntry | undefined;
}

/** Without an answer, nobody knows whether the server has done it. */
const isUnanswered = (error: unknown) => !(error instanceof RequestError) || error.kind === 'away';

/**
 * Restores or removes entries of the trash. The notices say only what the server has confirmed. Everything
 * here goes on when the user leaves the page.
 */
export function useTrashWork(): { work: TrashWork | undefined; start: (order: Order) => void } {
  const app = useApp();
  const { language } = app;
  const queries = useQueryClient();
  const failureText = useFailureText();
  const work = useSyncExternalStore(subscribeToWork, currentWork);
  /** Loads the trash again, also when another page is open. Returns whether the server has sent it. */
  const loadAgain = async (): Promise<boolean> => {
    try {
      const all = { queryKey: [trash], refetchType: 'all' } as const;
      await queries.invalidateQueries(all, { throwOnError: true });
      return true;
    } catch (error) {
      // The open page of the list does not exist anymore. That is an answer too.
      return error instanceof RequestError && error.kind === 'missing';
    }
  };
  const { mutate } = useMutation({
    mutationFn: ({ ids }: Order) =>
      runWork('empty', ids, async (action, documents) => {
        const answer = await api.POST('/api/trash/', { body: { action, documents } });
        return body(answer).doc_ids;
      }),
    onSuccess: (_, { ids, versions, entry }) => {
      const { text } = language.current();
      const { done = 0, total = 0 } = currentWork() ?? {};
      if (done < total) {
        notify({ kind: 'info', text: text('trash-less-deleted', { done, total }) }, { isKept: true });
        return;
      }
      if (!entry) {
        const message = versions === ids.length ? 'trash-deleted-versions' : 'trash-deleted-many';
        notify({ kind: 'good', text: text(message, { count: done }) }, { isKept: true });
        return;
      }
      const title = entry.title || text('untitled', { id: String(entry.root_document ?? entry.id) });
      const isVersion = entry.root_document !== null;
      const message = isVersion ? 'trash-deleted-version' : 'trash-deleted';
      notify({ kind: 'good', text: text(message, { title }) }, { isKept: true });
    },
    onError: async (error) => {
      const { text } = language.current();
      const { done = 0, total = 0 } = currentWork() ?? {};
      const say = (message: string, details?: string) => notify({ kind: 'alarm', text: message, details });
      if (isUnanswered(error)) return say(text('trash-delete-open', { done, total }), failureText(error));
      if (error instanceof RequestError && error.kind === 'broken') {
        const isLoaded = await loadAgain();
        const message = text('trash-delete-broken', { done, total });
        const ofList = text(isLoaded ? 'trash-loaded-again' : 'trash-not-loaded');
        return say(`${message} ${ofList}`, failureText(error));
      }
      if (error instanceof RequestError && error.kind === 'refused') {
        return say(text('trash-delete-changed', { done, total }));
      }
      say(`${text('trash-delete-failed', { done, total })} ${failureText(error)}`);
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
  const start = (order: Order) => {
    if (currentWork()) return;
    if (order.action === 'restore') {
      const { ids, entry, versions } = order;
      const root = entry?.root_document ?? undefined;
      const title =
        entry && (entry.title || language.current().text('untitled', { id: String(root ?? entry.id) }));
      void restore(app, { ids, title, root, areVersions: versions === ids.length });
    } else if (beginWork('empty', order.ids.length)) mutate(order);
  };
  return { work, start };
}

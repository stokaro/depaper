import type { MutationOptions } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';
import { api, body, RequestError } from '../api/client.ts';
import { type TrashEntry, trash } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { textOfFailure } from '../parts/message.tsx';
import { type App, useApp } from '../start/app.tsx';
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

/** For several entries. The second text is for single versions only, because no document is gone or back then. */
const doneTexts = {
  restore: { documents: 'trash-restored-many', versions: 'trash-restored-versions' },
  empty: { documents: 'trash-deleted-many', versions: 'trash-deleted-versions' },
} as const;

/** Without an answer, nobody knows whether the server has done it. */
const isUnanswered = (error: unknown) => !(error instanceof RequestError) || error.kind === 'away';

/**
 * Restores or removes entries of the trash, and returns false while there is other work. The notices say only
 * what the server has confirmed. Everything here goes on when the user leaves the page.
 */
export function startTrashWork(
  { language, queries }: Pick<App, 'language' | 'queries'>,
  order: Order,
): boolean {
  if (!beginWork(order.action, order.ids.length)) return false;
  const failureText = (error: unknown) => textOfFailure(error, language.current().text);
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
  // It is a mutation as everywhere else, so the frame hears of a failure.
  const options: MutationOptions<void, Error, Order> = {
    mutationFn: ({ action, ids }) =>
      runWork(action, ids, async (_, documents) => {
        const answer = await api.POST('/api/trash/', { body: { action, documents } });
        return body(answer).doc_ids;
      }),
    onSuccess: (_, { action, ids, versions, entry }) => {
      const { text } = language.current();
      const { done = 0, total = 0 } = currentWork() ?? {};
      if (action === 'empty' && done < total) {
        notify({ kind: 'info', text: text('trash-less-deleted', { done, total }) }, { isKept: true });
        return;
      }
      if (!entry) {
        const message = doneTexts[action][versions === ids.length ? 'versions' : 'documents'];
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
    onError: async (error, { action }) => {
      const { text } = language.current();
      const { done = 0, total = 0 } = currentWork() ?? {};
      const say = (message: string, details?: string) => notify({ kind: 'alarm', text: message, details });
      if (isUnanswered(error)) {
        return say(
          action === 'restore' ? text('trash-restore-open') : text('trash-delete-open', { done, total }),
          failureText(error),
        );
      }
      // The error can have come before or after the change, so only the list has the truth.
      if (error instanceof RequestError && error.kind === 'broken') {
        const isLoaded = await loadAgain();
        const message =
          action === 'restore' ? text('trash-restore-broken') : text('trash-delete-broken', { done, total });
        const ofList = text(isLoaded ? 'trash-loaded-again' : 'trash-not-loaded');
        return say(`${message} ${ofList}`, failureText(error));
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
      const message =
        action === 'restore' ? text('trash-restore-failed') : text('trash-delete-failed', { done, total });
      say(`${message} ${failureText(error)}`);
    },
    // The buttons wait for the new list, so nobody presses on a row that is on its way out.
    onSettled: async () => {
      for (const key of ['documents', 'documents-state', 'document']) {
        void queries.invalidateQueries({ queryKey: [key] });
      }
      await queries.invalidateQueries({ queryKey: [trash] });
      endWork();
    },
  };
  // `onError` has said it.
  queries
    .getMutationCache()
    .build(queries, queries.defaultMutationOptions(options))
    .execute(order)
    .catch(() => {});
  return true;
}

/** For somebody who does not look at the trash, and cannot see that it is busy. */
export function restoreWhenFree(app: Pick<App, 'language' | 'queries'>, ids: readonly number[]): void {
  if (startTrashWork(app, { action: 'restore', ids, versions: 0 })) return;
  const stop = subscribeToWork(() => {
    if (currentWork()) return;
    stop();
    restoreWhenFree(app, ids);
  });
}

export function useTrashWork(): { work: TrashWork | undefined; start: (order: Order) => void } {
  const app = useApp();
  const work = useSyncExternalStore(subscribeToWork, currentWork);
  return { work, start: (order) => void startTrashWork(app, order) };
}

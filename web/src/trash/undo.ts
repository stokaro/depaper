/** Takes a deletion back that has just happened. The user does not look at the trash for it. */

import { api, body } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { allInTrash } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { textOfFailure } from '../parts/message.tsx';
import type { App } from '../start/app.tsx';
import { atOnce, beginWork, currentWork, endWork, subscribeToWork } from './work.ts';

/** So often the work goes on after a failure that has changed something. */
const mostTries = 5;

export interface Undone {
  /** How many documents are back. */
  done: number;
  /** The ones that are still in the trash, as far as this page knows. */
  left: readonly number[];
  /** Why it has stopped. */
  error?: unknown;
}

/**
 * Brings back what is still in the trash, in portions. The server refuses a whole portion because of one document
 * that is not there any more. So after each failure, this looks again what is left, and goes on with that.
 */
export async function bringBack(
  ids: readonly number[],
  idsInTrash: () => Promise<readonly number[]>,
  send: (ids: number[]) => Promise<readonly number[]>,
): Promise<Undone> {
  let done = 0;
  let left = ids;
  const stillThere = async (all: readonly number[]) => {
    const there = new Set(await idsInTrash());
    return all.filter((id) => there.has(id));
  };
  try {
    left = await stillThere(ids);
    for (let tries = 0; left.length; ) {
      const part = left.slice(0, atOnce);
      try {
        done += (await send(part)).length;
        left = left.slice(part.length);
      } catch (error) {
        const now = await stillThere(left).catch(() => {
          throw error;
        });
        // Without an answer, the server can have done it.
        if (isAway(error)) done += part.filter((id) => !now.includes(id)).length;
        tries += 1;
        const isStuck = now.length === left.length || tries >= mostTries;
        left = now;
        if (isStuck && left.length) throw error;
      }
    }
    return { done, left };
  } catch (error) {
    return { done, left, error };
  }
}

/** The trash does one thing at a time. */
const whenFree = (): Promise<void> =>
  new Promise((resolve) => {
    if (!currentWork()) return resolve();
    const stop = subscribeToWork(() => {
      if (currentWork()) return;
      stop();
      resolve();
    });
  });

function tell(app: Pick<App, 'language' | 'queries'>, total: number, { done, left, error }: Undone): void {
  const { text } = app.language.current();
  const link = { to: '/trash', text: text('open-trash') };
  if (error === undefined) {
    if (done === total)
      return void notify(
        { kind: 'good', text: text('trash-restored-many', { count: done }) },
        { isKept: true },
      );
    const words = done ? text('undo-some', { count: done, gone: total - done }) : text('undo-none');
    return void notify({ kind: 'info', text: words }, { isKept: true });
  }
  const words = isAway(error) ? 'undo-unanswered' : done ? 'undo-partly' : 'undo-failed';
  notify({
    kind: 'alarm',
    text: text(words, { done, total }),
    details: textOfFailure(error, text),
    link,
    // What is left keeps its way back.
    undo: { text: text('undo'), run: () => void undoDeletion(app, left) },
  });
}

/** Restores these documents, and says how many are back. It goes on when the user opens another page. */
export async function undoDeletion(
  app: Pick<App, 'language' | 'queries'>,
  ids: readonly number[],
): Promise<void> {
  while (!beginWork('restore', ids.length)) await whenFree();
  const { queries } = app;
  const send = async (documents: number[]) =>
    body(await api.POST('/api/trash/', { body: { action: 'restore', documents } })).doc_ids;
  // It is a mutation as everywhere else, so the frame hears when the session is over.
  const change = queries.getMutationCache().build(
    queries,
    queries.defaultMutationOptions({
      mutationFn: async () => {
        const undone = await bringBack(ids, async () => (await allInTrash()).map(({ id }) => id), send);
        tell(app, ids.length, undone);
        if (undone.error !== undefined) throw undone.error;
      },
    }),
  );
  try {
    await change.execute(undefined).catch(() => {});
  } finally {
    endWork();
    for (const key of ['documents', 'documents-state', 'document', 'trash'])
      void queries.invalidateQueries({ queryKey: [key] });
  }
}

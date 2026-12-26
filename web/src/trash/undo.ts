/** Brings documents back from the trash, also very many: after "Undo", and for "Restore all". */

import { api, body } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { allInTrash } from '../api/queries.ts';
import { LiveText, notify } from '../notices/store.ts';
import { textOfFailure } from '../parts/message.tsx';
import type { App } from '../start/app.tsx';
import { atOnce, beginWork, currentWork, endWork, subscribeToWork, tellWork } from './work.ts';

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
  tellDone: (done: number) => void = () => {},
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
        tellDone(done);
      } catch (error) {
        const now = await stillThere(left).catch(() => {
          throw error;
        });
        // Without an answer, the server can have done it.
        if (isAway(error)) done += part.filter((id) => !now.includes(id)).length;
        tries += 1;
        const isStuck = now.length === left.length || tries >= mostTries;
        left = now;
        tellDone(done);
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

/** What comes back. */
export interface Restored {
  ids: readonly number[];
  /** Of a single document. */
  title?: string | undefined;
  /** All of them are single versions of documents that stay, so no document comes back. */
  areVersions?: boolean;
}

type Place = Pick<App, 'language' | 'queries'>;

function tell(app: Place, restored: Restored, { done, left, error }: Undone): void {
  const { text } = app.language.current();
  const { ids, title, areVersions = false } = restored;
  const total = ids.length;
  if (error === undefined && done === total) {
    const [only] = ids;
    const link = title !== undefined && {
      link: { to: `/documents/${only}/details`, text: text('open-document', { title }) },
    };
    const words = areVersions ? 'trash-restored-versions' : 'trash-restored-many';
    return void notify(
      {
        kind: 'good',
        text: title === undefined ? text(words, { count: done }) : text('trash-restored', { title }),
        ...link,
      },
      { isKept: true },
    );
  }
  if (error === undefined) {
    const words = done ? text('undo-some', { count: done, gone: total - done }) : text('undo-none');
    return void notify({ kind: 'info', text: words }, { isKept: true });
  }
  const words = isAway(error) ? 'undo-unanswered' : done ? 'undo-partly' : 'undo-failed';
  notify({
    kind: 'alarm',
    text: text(words, { done, total }),
    details: textOfFailure(error, text),
    link: { to: '/trash', text: text('open-trash') },
    // What is left keeps its way back.
    undo: { text: text('undo'), run: () => void restore(app, { ...restored, ids: left }) },
  });
}

/** Milliseconds. A short work needs no notice about its progress. */
const untilProgress = 1000;

/** Shows how far the work is, as soon as it takes longer. */
function showProgress({ language }: Place, count: number) {
  const words = (id: 'undo-waiting' | 'undo-progress', done = 0) =>
    language.current().text(id, { count, done });
  const live = new LiveText(words('undo-waiting'));
  let close = () => {};
  const timer = setTimeout(() => {
    close = notify({ kind: 'info', text: live.current(), live }, { isKept: true, stays: true });
  }, untilProgress);
  return {
    set: (done: number) => live.set(words('undo-progress', done), done / count),
    end: () => {
      clearTimeout(timer);
      close();
    },
  };
}

/**
 * Restores these documents, and says how many are back. It goes on when the user opens another page, but not when
 * they close the tab. So the browser asks before that, see `load.ts`.
 */
export async function restore(app: Place, restored: Restored): Promise<void> {
  const { ids } = restored;
  const { queries } = app;
  const progress = showProgress(app, ids.length);
  while (!beginWork('restore', ids.length)) await whenFree();
  progress.set(0);
  const send = async (documents: number[]) =>
    body(await api.POST('/api/trash/', { body: { action: 'restore', documents } })).doc_ids;
  // It is a mutation as everywhere else, so the frame hears when the session is over.
  const change = queries.getMutationCache().build(
    queries,
    queries.defaultMutationOptions({
      mutationFn: async () => {
        const idsInTrash = async () => (await allInTrash()).map(({ id }) => id);
        const undone = await bringBack(ids, idsInTrash, send, (done) => {
          tellWork(done);
          progress.set(done);
        });
        progress.end();
        tell(app, restored, undone);
        if (undone.error !== undefined) throw undone.error;
      },
    }),
  );
  try {
    await change.execute(undefined).catch(() => {});
    for (const key of ['documents', 'documents-state', 'document'])
      void queries.invalidateQueries({ queryKey: [key] });
    // The buttons of the trash wait for the new list, so nobody presses on a row that is on its way out.
    await queries.invalidateQueries({ queryKey: ['trash'] });
  } finally {
    progress.end();
    endWork();
  }
}

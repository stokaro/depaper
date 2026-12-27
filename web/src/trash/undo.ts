/** Brings entries back from the trash, including after "Undo" and "Restore all". */

import { api, body, RequestError } from '../api/client.ts';
import { canPass, isAway } from '../api/failure.ts';
import { answerLimit, whenBack } from '../api/server-state.ts';
import { notify } from '../notices/store.ts';
import { textOfFailure } from '../parts/message.tsx';
import type { App } from '../start/app.tsx';
import { beginWork, currentWork, endWork, submittedWork, subscribeToWork } from './work.ts';

const whenFree = (): Promise<void> =>
  new Promise((resolve) => {
    if (!currentWork()) return resolve();
    const stop = subscribeToWork(() => {
      if (currentWork()) return;
      stop();
      resolve();
    });
  });

export interface Restored {
  ids: readonly number[];
  title?: string | undefined;
  root?: number | undefined;
  areVersions?: boolean;
}

type Place = Pick<App, 'language' | 'queries'>;

function tell(app: Place, { ids, title, root, areVersions }: Restored, done: number): void {
  const { text } = app.language.current();
  if (done !== ids.length) {
    const words = done ? text('undo-some', { count: done, gone: ids.length - done }) : text('undo-none');
    notify({ kind: 'info', text: words }, { isKept: true });
    return;
  }
  const link = title !== undefined && {
    link: { to: `/documents/${root ?? ids[0]}/details`, text: text('open-document', { title }) },
  };
  const many = areVersions ? 'trash-restored-versions' : 'trash-restored-many';
  const one = areVersions ? 'trash-restored-version' : 'trash-restored';
  notify(
    { kind: 'good', text: title === undefined ? text(many, { count: done }) : text(one, { title }), ...link },
    { isKept: true },
  );
}

class RestoreFailed extends Error {}

async function waitForRestore(id: number): Promise<number> {
  const pauses = [500, 1000, 2000, 4000, 8000];
  for (let turn = 0; ; turn += 1) {
    try {
      const { status, result } = body(
        await api.GET('/api/trash/restore/{id}/', {
          params: { path: { id } },
          signal: answerLimit(),
        }),
      );
      if (status === 'success' && typeof result.document_count === 'number') return result.document_count;
      if (status !== 'pending' && status !== 'started') {
        const reason = result.error_message;
        throw new RestoreFailed(typeof reason === 'string' ? reason : undefined);
      }
    } catch (error) {
      if (!canPass(error)) throw error;
      await whenBack();
    }
    await new Promise((resolve) => setTimeout(resolve, pauses[Math.min(turn, pauses.length - 1)]));
  }
}

export async function restore(app: Place, restored: Restored): Promise<void> {
  const { ids } = restored;
  if (!ids.length) return;
  const { queries, language } = app;
  let endNotice = () => {};
  const close = setTimeout(() => {
    endNotice = notify(
      { kind: 'info', text: language.current().text('undo-waiting', { count: ids.length }) },
      { isKept: true, stays: true },
    );
  }, 1000);
  const stop = () => {
    clearTimeout(close);
    endNotice();
  };
  while (!beginWork('restore', ids.length)) await whenFree();
  let accepted = false;
  const change = queries.getMutationCache().build(
    queries,
    queries.defaultMutationOptions({
      mutationFn: async () => {
        const { id } = body(await api.POST('/api/trash/restore/', { body: { documents: [...ids] } }));
        accepted = true;
        submittedWork();
        stop();
        endNotice = notify(
          { kind: 'info', text: language.current().text('undo-progress', { count: ids.length }) },
          { isKept: true, stays: true },
        );
        return waitForRestore(id);
      },
    }),
  );
  try {
    const done = await change.execute(undefined);
    tell(app, restored, done);
  } catch (error) {
    const { text } = language.current();
    let words = text('trash-restore-failed');
    const details = error instanceof RestoreFailed ? error.message : textOfFailure(error, text);
    if (isAway(error) || (accepted && !(error instanceof RestoreFailed))) words = text('trash-restore-open');
    else if (error instanceof RequestError && error.kind === 'broken') {
      const loaded = await queries
        .invalidateQueries({ queryKey: ['trash'], refetchType: 'all' }, { throwOnError: true })
        .then(
          () => true,
          () => false,
        );
      words = `${text('trash-restore-broken')} ${text(loaded ? 'trash-loaded-again' : 'trash-not-loaded')}`;
    } else if (error instanceof RequestError && error.kind === 'full') {
      words = `${words} ${details}`;
    }
    notify({ kind: 'alarm', text: words, details, link: { to: '/trash', text: text('open-trash') } });
  } finally {
    stop();
    for (const key of ['documents', 'documents-state', 'document'])
      void queries.invalidateQueries({ queryKey: [key] });
    await queries.invalidateQueries({ queryKey: ['trash'] });
    endWork();
  }
}

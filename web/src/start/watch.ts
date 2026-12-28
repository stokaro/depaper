import { takeServerNotice } from '../address.ts';
import { RequestError } from '../api/client.ts';
import { canPass } from '../api/failure.ts';
import { hasLostChange, serverState, setFailing, signedIn, subscribeToBack } from '../api/server-state.ts';
import { myselfQuery } from '../api/start-queries.ts';
import { forgetOpen, resumeOpen } from '../documents/open/kept.ts';
import { notify } from '../notices/store.ts';
import { forgetUnsaved } from '../parts/unsaved.tsx';
import type { App } from './app.tsx';
import { askFailedQueries, watchQueries } from './failing.ts';
import { type TabMessage, tabs } from './load.ts';

/**
 * Looks whether the user has a session again. The page of another user must not
 * stay open, so it is loaded again.
 */
export async function checkSession({ queries, myself, language }: App): Promise<void> {
  try {
    const { user } = await queries.fetchQuery({ ...myselfQuery, staleTime: 0 });
    if (user.id !== myself.user.id) {
      forgetUnsaved();
      forgetOpen();
      return location.reload();
    }
  } catch (error) {
    if (error instanceof RequestError && error.kind === 'forbidden') forgetOpen();
    // Still no session, or no answer. The dialog stays.
    if (error instanceof RequestError) return;
    throw error;
  }
  resumeOpen(myself.user.id);
  // Two reasons to look can come at the same time, for example the message of a tab and the focus.
  if (serverState() !== 'signed-out') return;
  signedIn();
  if (!hasLostChange()) {
    notify({ kind: 'info', text: language.current().text('signed-in-again') });
    return;
  }
  const close = notify({ kind: 'info', text: language.current().text('signed-in-unsaved') });
  // It asks for a save, and this would be wrong after one.
  const stop = queries.getMutationCache().subscribe(({ mutation }) => {
    if (mutation?.state.status !== 'success') return;
    close();
    stop();
  });
}

/** Connects the parts that wait for something from outside of the page. */
export function watchServer(app: App): void {
  const { queries, preferences, language, failure } = app;
  watchQueries(queries);
  const waitForStart = (error: unknown) => setFailing(app, canPass(error) ? 'page' : undefined);
  if (failure) waitForStart(failure);
  subscribeToBack((isAll) => {
    // Without the first answer there is nothing to continue with. The page begins again when it is there.
    if (failure) {
      const question = queries.fetchQuery({ ...myselfQuery, staleTime: 0 });
      return void question.then(() => location.reload(), waitForStart);
    }
    if (isAll) queries.invalidateQueries();
    else askFailedQueries(queries);
  });
  // A refused change means that the rights of the user are not the ones that this page knows. With the new
  // ones, the buttons that the server refuses go away.
  queries.getMutationCache().subscribe((event) => {
    if (event.type !== 'updated' || event.action.type !== 'error') return;
    const { error } = event.action;
    if (error instanceof RequestError && error.kind === 'forbidden') queries.invalidateQueries();
  });
  tabs.addEventListener('message', ({ data }: MessageEvent<TabMessage>) => {
    if (data === 'signed-in') checkSession(app);
    if (data === 'signed-out') forgetOpen();
    // A failure here is no reason for a message: the next change reads the preferences again.
    if (data === 'preferences-changed' && !failure) preferences.refresh().catch(() => {});
  });
  const notice = failure ? undefined : takeServerNotice();
  if (notice === 'signed-in') {
    const { first_name, username } = app.myself.user;
    notify({ kind: 'good', text: language.current().text('welcome', { name: first_name || username }) });
  }
  // The address of a link leads to the sign-in page, and that one leads here.
  if (notice === 'share-link-missing')
    notify({ kind: 'alarm', text: language.current().text('share-visit') });
}

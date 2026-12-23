import { myselfQuery } from '../api/queries.ts';
import { serverState, subscribeToServer } from '../api/server-state.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { readPreference } from '../preferences/table.ts';
import type { App } from '../start/app.tsx';
import { currentMyself } from '../start/myself.ts';
import { uploadServer } from './server.ts';
import { type Upload, UploadStore } from './store.ts';
import { outcomeText } from './text.ts';

/** Milliseconds between two questions, while an import runs, and while only another program could start one. */
const pauses = { open: 1000, idle: 20_000 };
/** A failure in every file of a large folder must not cover the page with popups. */
const popupsInTenSeconds = 3;

/** Creates the store of the uploads and asks the server as long as the page is open. */
export function startUploads(app: Omit<App, 'uploads'>): UploadStore {
  const { queries, preferences, language, myself } = app;
  let popups: number[] = [];
  let hasNewDocuments = false;

  const onFinished = (upload: Upload) => {
    const { name, step, outcome } = upload;
    // The rights have changed, and the button must follow.
    if (outcome?.kind === 'refused' && outcome.reason === 'forbidden')
      queries.invalidateQueries(myselfQuery, { cancelRefetch: false });
    if (step === 'done') hasNewDocuments = true;
    const isFailure = step === 'failed';
    const wants = isFailure ? 'notifications.consumer_failed' : 'notifications.consumer_success';
    if (step === 'handed-over' || !readPreference(preferences.current(), wants)) return;
    popups = popups.filter((time) => time > Date.now() - 10_000);
    const hasPopup = isFailure && popups.length < popupsInTenSeconds;
    if (hasPopup) popups.push(Date.now());
    const document = outcome?.document;
    // Without an answer, nobody knows whether the server has added the file.
    const isLost = outcome?.kind === 'refused' && outcome.reason === 'lost';
    const failure = isLost ? 'upload-lost-notice' : 'upload-failed-notice';
    notify(
      {
        kind: isFailure ? 'alarm' : 'good',
        text: language.text(isFailure ? failure : 'upload-done-notice', { name }),
        details: outcome && outcomeText(language, outcome),
        ...(document && {
          link: {
            to: `/documents/${document.id}/details`,
            text: document.title || language.text('untitled', { id: String(document.id) }),
          },
        }),
      },
      // A failure stays in the panel. The bell has the results, which are no reason for a popup.
      { isKept: !isFailure, hasPopup },
    );
  };

  const uploads = new UploadStore(uploadServer(myself.user.id), onFinished, () =>
    may(currentMyself(app), 'view_paperlesstask'),
  );

  let timer: ReturnType<typeof setTimeout> | undefined;
  let isAsking = false;
  const askSoon = (pause: number) => {
    clearTimeout(timer);
    timer = setTimeout(ask, pause);
  };
  const ask = async () => {
    if (isAsking) return;
    // A hidden tab asks only for its own files.
    if (serverState() === 'ready' && (uploads.hasOpenTasks() || !document.hidden)) {
      isAsking = true;
      // The frame tells about a server that is away. The next question comes in any case.
      await uploads.ask().catch(() => {});
      isAsking = false;
      // Once for all files of this answer. A list can be large.
      if (hasNewDocuments) queries.invalidateQueries({ queryKey: ['documents'] });
      hasNewDocuments = false;
    }
    askSoon(uploads.hasOpenTasks() ? pauses.open : pauses.idle);
  };
  void ask();
  let hadOpenTasks = false;
  uploads.subscribe(() => {
    if (uploads.hasOpenTasks() && !hadOpenTasks) askSoon(pauses.open);
    hadOpenTasks = uploads.hasOpenTasks();
  });
  document.addEventListener('visibilitychange', () => !document.hidden && ask());
  subscribeToServer((state) => {
    if (state !== 'ready') return;
    uploads.resume();
    void ask();
  });
  window.addEventListener('beforeunload', (event) => uploads.hasTransfers() && event.preventDefault());
  return uploads;
}

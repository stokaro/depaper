import { myselfQuery } from '../api/queries.ts';
import { serverState, subscribeToServer } from '../api/server-state.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { readPreference } from '../preferences/table.ts';
import type { App } from '../start/app.tsx';
import { currentMyself } from '../start/myself.ts';
import { progressFrom } from './progress.ts';
import { uploadServer } from './server.ts';
import { type Upload, UploadStore } from './store.ts';
import { keptLines, outcomeText } from './text.ts';

/**
 * Milliseconds between two questions without the live connection, while an import runs, and while only another
 * program could start one. With the connection, a question follows only a message that leaves something open.
 */
const pauses = { open: 1000, idle: 20_000, message: 200 };
/** A failure in every file of a large folder must not cover the page with popups. */
const popupsInTenSeconds = 3;

/** Creates the store of the uploads and asks the server as long as the page is open. */
export function startUploads(app: Omit<App, 'uploads'>, loadLists: () => void): UploadStore {
  const { queries, preferences, language, myself, live } = app;
  let popups: number[] = [];

  const linkTo = (document: { id: number; title: string } | undefined) =>
    document && {
      link: {
        to: `/documents/${document.id}/details`,
        text: document.title || language.current().text('untitled', { id: String(document.id) }),
      },
    };

  const onFinished = (upload: Upload) => {
    const { name, step, outcome } = upload;
    // The rights have changed, and the button must follow.
    if (outcome?.kind === 'refused' && outcome.reason === 'forbidden')
      queries.invalidateQueries(myselfQuery, { cancelRefetch: false });
    if (step === 'done') loadLists();
    const kept = outcome?.kind === 'imported' ? outcome.kept : undefined;
    if (kept)
      // The user has the same pages twice, and wanted something else. So this is no matter of a preference.
      return void notify({
        kind: 'alarm',
        text: language.current().text('kept-notice', { name }),
        details: keptLines(language.current(), kept).join('\n'),
        ...linkTo(outcome?.document),
      });
    const isFailure = step === 'failed';
    const wants = isFailure ? 'notifications.consumer_failed' : 'notifications.consumer_success';
    if (step === 'handed-over' || !readPreference(preferences.current(), wants)) return;
    popups = popups.filter((time) => time > Date.now() - 10_000);
    const hasPopup = isFailure && popups.length < popupsInTenSeconds;
    if (hasPopup) popups.push(Date.now());
    // Without an answer, nobody knows whether the server has added the file.
    const isLost = outcome?.kind === 'refused' && outcome.reason === 'lost';
    const failure = isLost ? 'upload-lost-notice' : 'upload-failed-notice';
    notify(
      {
        kind: isFailure ? 'alarm' : 'good',
        text: language.current().text(isFailure ? failure : 'upload-done-notice', { name }),
        details: outcome && outcomeText(language.current(), outcome),
        ...linkTo(outcome?.document),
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
  /** The connection was closed for a time, and no message tells what has happened. */
  let hasGap = true;
  const hasQuestion = () => hasGap || uploads.hasQuestion();
  const askSoon = (pause: number) => {
    clearTimeout(timer);
    timer = setTimeout(ask, pause);
  };
  const ask = async () => {
    if (isAsking) return;
    // A hidden tab asks only for its own files.
    const isWanted = live.isOpen ? hasQuestion() : uploads.hasOpenTasks() || !document.hidden;
    if (serverState() === 'ready' && isWanted) {
      isAsking = true;
      hasGap = false;
      // The frame tells about a server that is away. The next question comes in any case.
      await uploads.ask().catch(() => {
        hasGap = true;
      });
      isAsking = false;
    }
    if (!live.isOpen) askSoon(uploads.hasOpenTasks() ? pauses.open : pauses.idle);
    else if (hasQuestion()) askSoon(pauses.open);
    hadReason = hasReason();
  };
  /** Whether the next question should come soon. */
  const hasReason = () => (live.isOpen ? hasQuestion() : uploads.hasOpenTasks());
  let hadReason = false;
  const askWithReason = () => {
    if (hasReason() && !hadReason) askSoon(live.isOpen ? pauses.message : pauses.open);
    hadReason = hasReason();
  };
  uploads.subscribe(askWithReason);

  live.listen({
    onMessage: (message) => {
      const heard = progressFrom(message);
      // An administrator hears about the files of all users.
      if (heard?.owner === myself.user.id) uploads.hear(heard.progress);
      else if (heard?.hasDocument) loadLists();
      askWithReason();
    },
    onChange: () => {
      hasGap = true;
      void ask();
    },
  });
  void ask();
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) void ask();
  });
  window.addEventListener('online', () => void ask());
  subscribeToServer((state) => {
    if (state !== 'ready') return;
    uploads.resume();
    void ask();
  });
  window.addEventListener('beforeunload', (event) => uploads.hasTransfers() && event.preventDefault());
  return uploads;
}

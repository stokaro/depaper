import { canPass, requestDetails } from '../api/failure.ts';
import { serverState, setFailing, subscribeToBack } from '../api/server-state.ts';
import { myselfQuery } from '../api/start-queries.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { readPreference } from '../preferences/table.ts';
import type { App } from '../start/app.tsx';
import { currentMyself } from '../start/myself.ts';
import { progressFrom } from './progress.ts';
import { uploadServer } from './server.ts';
import { type Upload, UploadStore } from './store.ts';
import { taskFrom } from './task.ts';
import { keptLines, outcomeText } from './text.ts';

/**
 * Milliseconds between two questions without the live connection, while an import runs, and while only another
 * program could start one. With the connection, a question follows only a message that leaves something open.
 */
const pauses = { open: 1000, idle: 20_000, message: 200 };
/** Milliseconds. An address that fails is not asked faster than this. */
const longestPause = 30_000;
/** After so many failures, the page says that the state of the imports does not load. */
const lasting = 3;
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

  const onFinished = (upload: Upload, error?: unknown) => {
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
    const details = outcome && outcomeText(language.current(), outcome);
    notify(
      {
        kind: isFailure ? 'alarm' : 'good',
        text: language.current().text(isFailure ? failure : 'upload-done-notice', { name }),
        details: details && requestDetails(error, details),
        ...linkTo(outcome?.document),
      },
      { isKept: true, hasPopup },
    );
  };

  const uploads = new UploadStore(uploadServer(myself.user.id, live), onFinished, () =>
    may(currentMyself(app), 'view_paperlesstask'),
  );

  let timer: ReturnType<typeof setTimeout> | undefined;
  let isAsking = false;
  // A proxy can drop the query string and still deliver heartbeats.
  let receivesTasks = false;
  /** The connection was closed for a time, and no message tells what has happened. */
  let hasGap = true;
  /** How often the question has failed since the last answer. */
  let failures = 0;
  const hasQuestion = () => hasGap || uploads.hasQuestion();
  const askSoon = (pause: number) => {
    clearTimeout(timer);
    timer = setTimeout(ask, pause);
  };
  const ask = async () => {
    if (isAsking) return;
    // A hidden tab asks only for its own files.
    const isWanted = receivesTasks ? hasQuestion() : uploads.hasOpenTasks() || !document.hidden;
    if (serverState() === 'ready' && isWanted) {
      isAsking = true;
      hasGap = false;
      const error = await uploads.ask().then(
        () => undefined,
        (error: unknown) => error ?? new Error('The question has failed'),
      );
      isAsking = false;
      failures = error ? failures + 1 : 0;
      if (error) hasGap = true;
      hadReason = hasReason();
      const part = failures >= lasting ? 'imports' : 'quiet';
      setFailing(uploads, canPass(error) ? part : undefined);
      // `subscribeToBack()` says when to ask again.
      if (canPass(error)) return clearTimeout(timer);
    } else setFailing(uploads);
    const slower = failures && Math.min(1000 * 2 ** failures, longestPause);
    if (!receivesTasks) askSoon(Math.max(uploads.hasOpenTasks() ? pauses.open : pauses.idle, slower));
    else if (hasQuestion()) askSoon(Math.max(pauses.open, slower));
    hadReason = hasReason();
  };
  /** Whether the next question should come soon. */
  const hasReason = () => (receivesTasks ? hasQuestion() : uploads.hasOpenTasks());
  let hadReason = false;
  const askWithReason = () => {
    if (hasReason() && !hadReason) askSoon(receivesTasks ? pauses.message : pauses.open);
    hadReason = hasReason();
  };
  uploads.subscribe(askWithReason);

  live.listen({
    onMessage: (message) => {
      if (message.type === 'import_lookup' && message.data === null) uploads.receive(null);
      if (message.type === 'import_tasks' && (message.data === null || Array.isArray(message.data))) {
        if (!receivesTasks) {
          receivesTasks = true;
          uploads.connected(true);
          hasGap = true;
        }
        uploads.receive(message.data?.map(taskFrom) ?? null);
        if (hasGap) void ask();
        else askWithReason();
        return;
      }
      const heard = progressFrom(message);
      // An administrator hears about the files of all users.
      if (heard && (heard.ownImport ?? heard.owner === myself.user.id)) uploads.hear(heard.progress);
      else if (heard?.hasDocument) loadLists();
      askWithReason();
    },
    onChange: (isOpen) => {
      if (isOpen) return;
      receivesTasks = false;
      uploads.connected(false);
      hasGap = true;
      void ask();
    },
  });
  // Give the live connection its first chance to send the list.
  askSoon(pauses.open);
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) void ask();
  });
  window.addEventListener('online', () => void ask());
  subscribeToBack(() => {
    uploads.resume();
    void ask();
  });
  window.addEventListener('beforeunload', (event) => uploads.hasTransfers() && event.preventDefault());
  return uploads;
}

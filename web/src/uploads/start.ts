import { pageAddress } from '../address.ts';
import { LiveConnection } from '../api/live.ts';
import { myselfQuery, trash } from '../api/queries.ts';
import { serverState, subscribeToServer } from '../api/server-state.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { readPreference } from '../preferences/table.ts';
import type { App } from '../start/app.tsx';
import { currentMyself } from '../start/myself.ts';
import { progressFrom } from './progress.ts';
import { uploadServer } from './server.ts';
import { type Upload, UploadStore } from './store.ts';
import { outcomeText } from './text.ts';

/**
 * Milliseconds between two questions without the live connection, while an import runs, and while only another
 * program could start one. With the connection, a question follows only a message that leaves something open.
 */
const pauses = { open: 1000, idle: 20_000, message: 200 };
/** Milliseconds between two times that the lists load again. Another user can import a thousand files. */
const pauseOfLists = 5000;
/** A failure in every file of a large folder must not cover the page with popups. */
const popupsInTenSeconds = 3;

/** Creates the store of the uploads and asks the server as long as the page is open. */
export function startUploads(app: Omit<App, 'uploads'>): UploadStore {
  const { queries, preferences, language, myself } = app;
  let popups: number[] = [];

  /** Loads what begins with this key, once for all messages that come together. A list can be large. */
  const loader = (key: string) => {
    let loaded = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    return () => {
      if (timer !== undefined) return;
      const pause = Math.max(pauses.message, loaded + pauseOfLists - Date.now());
      timer = setTimeout(() => {
        timer = undefined;
        loaded = Date.now();
        queries.invalidateQueries({ queryKey: [key] });
      }, pause);
    };
  };
  const loadLists = loader('documents');
  const loadTrash = loader(trash);

  const onFinished = (upload: Upload) => {
    const { name, step, outcome } = upload;
    // The rights have changed, and the button must follow.
    if (outcome?.kind === 'refused' && outcome.reason === 'forbidden')
      queries.invalidateQueries(myselfQuery, { cancelRefetch: false });
    if (step === 'done') loadLists();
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
        text: language.current().text(isFailure ? failure : 'upload-done-notice', { name }),
        details: outcome && outcomeText(language.current(), outcome),
        ...(document && {
          link: {
            to: `/documents/${document.id}/details`,
            text: document.title || language.current().text('untitled', { id: String(document.id) }),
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

  let wasOpen = false;
  const live = new LiveConnection({
    open: () => new WebSocket(`${location.origin.replace(/^http/, 'ws')}${pageAddress('ws/status/')}`),
    onMessage: (message) => {
      const heard = progressFrom(message);
      // An administrator hears about the files of all users.
      if (heard?.owner === myself.user.id) uploads.hear(heard.progress);
      else if (heard?.hasDocument) loadLists();
      // A document has gone to the trash, or it has come back. Only an open page of the trash asks the server.
      if (message.type === 'documents_deleted' || message.type === 'document_updated') loadTrash();
      askWithReason();
    },
    onChange: (isOpen) => {
      hasGap = true;
      if (isOpen && wasOpen) {
        loadLists();
        loadTrash();
      }
      wasOpen ||= isOpen;
      void ask();
    },
  });
  live.start();
  void ask();
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) return;
    live.check();
    void ask();
  });
  window.addEventListener('online', () => {
    live.renew();
    void ask();
  });
  subscribeToServer((state) => {
    if (state !== 'ready') return live.stop();
    live.start();
    uploads.resume();
    void ask();
  });
  window.addEventListener('beforeunload', (event) => uploads.hasTransfers() && event.preventDefault());
  return uploads;
}

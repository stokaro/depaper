/** What the user reads about the end of an operation. */

import { api, body } from '../../api/client.ts';
import { canPass } from '../../api/failure.ts';
import { answerLimit, whenBack } from '../../api/server-state.ts';
import { notify } from '../../notices/store.ts';
import { may } from '../../pages/table.ts';
import type { App } from '../../start/app.tsx';
import { currentMyself } from '../../start/myself.ts';
import { restore } from '../../trash/undo.ts';
import { chooseVersion, closeGone, openDocument } from '../open/list.ts';
import { type End, Operations } from './operations.ts';
import { linesOfNotes, listOf, type Notes, namedIn, notesFrom, type PageChange } from './pages.ts';
import { followReadings } from './readings.ts';
import { titlesOf, type Work } from './request.ts';

/** The answer about a task, if it is at its end. */
async function askForEnd(task_id: string): Promise<End | undefined> {
  const answer = body(
    await api.GET('/api/tasks/', { params: { query: { task_id } }, signal: answerLimit() }),
  );
  const [task] = 'results' in answer ? answer.results : [];
  if (!task || !['success', 'failure', 'revoked'].includes(task.status)) return undefined;
  const error = task.result_data?.error_message;
  return {
    isDone: task.status === 'success',
    error: typeof error === 'string' ? error : '',
    notes: notesFrom(task.result_data),
  };
}

/** How often the page asks what a task says about single documents. */
const mostQuestions = 4;

/** What the task says about single documents. Without an answer, nobody knows whether one was left out. */
async function askForNotes(taskId: string): Promise<Notes | undefined> {
  for (let count = 0; count < mostQuestions; count += 1) {
    try {
      const end = await askForEnd(taskId);
      if (end) return end.notes;
    } catch (error) {
      if (!canPass(error)) return undefined;
    }
    await whenBack();
  }
  return undefined;
}

/** What the notices about an operation need. */
export interface Sent {
  kind: 'change' | 'turn' | 'join' | 'pdf' | 'versions' | 'delete' | 'read' | 'workflow' | 'zones';
  count: number;
  /** The documents, if the page knows them. */
  documents?: readonly number[] | undefined;
  /** The version selected in the remaining document when a merge started. */
  selected?: number | undefined;
  /** Of a single document. */
  title?: string | undefined;
}

export const sentOf = (work: Work, count: number): Sent => {
  const { kind } = work;
  if (kind === 'versions') return { kind, count, selected: work.selected };
  return {
    kind:
      kind === 'turn' ||
      kind === 'pdf' ||
      kind === 'join' ||
      kind === 'delete' ||
      kind === 'read' ||
      kind === 'workflow' ||
      kind === 'zones'
        ? kind
        : 'change',
    count,
  };
};

const waitingTexts = {
  change: 'bulk-waiting',
  turn: 'turn-waiting',
  pdf: 'pdf-waiting',
  join: 'join-waiting',
  versions: 'combine-waiting',
  delete: 'delete-waiting',
  read: 'read-waiting',
  workflow: 'run-waiting',
  zones: 'zones-waiting',
} as const;
export const failedTexts = {
  change: 'bulk-failed',
  turn: 'turn-failed',
  pdf: 'pdf-failed',
  join: 'join-failed',
  versions: 'combine-failed',
  delete: 'delete-failed',
  read: 'read-failed',
  workflow: 'run-failed',
  zones: 'zones-failed',
} as const;
export const lostTexts = {
  change: 'bulk-unanswered',
  turn: 'turn-unanswered',
  pdf: 'pdf-unanswered',
  join: 'join-unanswered',
  versions: 'combine-unanswered',
  delete: 'delete-unanswered',
  read: 'read-unanswered',
  workflow: 'run-unanswered',
  zones: 'zones-unanswered',
} as const;
const unsureTexts = { turn: 'turn-ended', join: 'join-ended', pdf: 'pdf-ended' } as const;
const unknownTexts = {
  change: 'bulk-unknown',
  turn: 'turn-unknown',
  pdf: 'pdf-unknown',
  join: 'join-unknown',
  versions: 'combine-unknown',
  delete: 'delete-unknown',
  read: 'read-unknown',
  workflow: 'run-unknown',
  zones: 'zones-unknown',
} as const;

/** Milliseconds. Nobody tells about the end, so the list loads once more after a time. */
const guess = 5000;

export function createOperations(app: App): Operations<Sent> {
  const { live, language, queries } = app;
  const loadLists = () => {
    queries.invalidateQueries({ queryKey: ['documents'] });
    queries.invalidateQueries({ queryKey: ['document'] });
  };
  const asks = () => may(currentMyself(app), 'view_paperlesstask');
  const taskLink = (taskId: string) =>
    asks()
      ? {
          link: {
            to: `/tasks?${new URLSearchParams({ task_id: taskId })}`,
            text: language.current().text('title-tasks'),
          },
        }
      : {};
  /** The new files are ready. The list of the uploads shows how the archive takes them in. */
  const tellPages = async (
    kind: PageChange['kind'] | 'pdf',
    count: number,
    end: End,
    taskId: string,
  ): Promise<void> => {
    const notes = end.notes ?? (asks() ? await askForNotes(taskId) : undefined);
    const failed = notes?.failed.length ? notes.failed : (end.failures?.failed ?? []);
    const leftOut = [...failed, ...(notes?.leftOut ?? [])];
    const all = { leftOut, withoutBookmarks: notes?.withoutBookmarks ?? [] };
    const titles = await titlesOf(namedIn(all)).catch(() => new Map<number, string>());
    const { text } = language.current();
    const lines = [...(failed.length ? [] : [end.error]), ...linesOfNotes(all, titles, text)];
    if (failed.length && !notes) lines.push(text('pages-unsure'));
    const details = lines.filter(Boolean).join('\n') || undefined;
    const partial = notes?.failed.length ? leftOut.length < count : end.failures?.isPart;
    if (kind === 'turn' && partial) {
      const names = listOf(
        leftOut.map(({ id }) => id),
        titles,
        text,
        notes?.failed.length ? 0 : end.failures?.more,
      );
      return void notify({
        kind: 'alarm',
        text: text('turn-partly', { names }),
        details,
        ...taskLink(taskId),
      });
    }
    if (!end.isDone)
      return void notify({
        kind: 'alarm',
        text: text(failedTexts[kind], { count }),
        details,
        ...taskLink(taskId),
      });
    // A number would be a promise here, and who trusts it deletes a document whose pages are nowhere else.
    if (!notes) return void notify({ kind: 'info', text: text(unsureTexts[kind]) }, { isKept: true });
    const done = count - leftOut.length;
    if (!done) return void notify({ kind: 'alarm', text: text('pages-nothing'), details });
    const words = text(kind === 'pdf' ? 'pdf-done' : kind === 'turn' ? 'turn-done' : 'join-done', {
      count: done,
    });
    notify({ kind: done < count ? 'info' : 'good', text: words, details }, { isKept: true });
  };
  const tellRunFailure = async (kind: 'zones' | 'workflow', end: End, taskId: string) => {
    const notes = end.notes ?? (asks() ? await askForNotes(taskId) : undefined);
    const all = { leftOut: notes?.failed ?? [], withoutBookmarks: [] };
    const titles = await titlesOf(namedIn(all)).catch(() => new Map<number, string>());
    const { text } = language.current();
    // Keep instructions about an interruption or an uncertain change.
    const lines = [...linesOfNotes(all, titles, text), end.error].filter(Boolean);
    notify({
      kind: 'alarm',
      text: text(failedTexts[kind]),
      details: lines.join('\n') || undefined,
      ...taskLink(taskId),
    });
  };
  const operations = new Operations<Sent>(() => ({
    isLive: () => live.isOpen,
    ask: asks() ? askForEnd : undefined,
    tellWaiting: ({ kind, count }) =>
      notify(
        { kind: 'info', text: language.current().text(waitingTexts[kind], { count }) },
        { isKept: true, stays: true },
      ),
    tellEnd: ({ kind, count, documents, title, selected }, end, taskId) => {
      const { text } = language.current();
      if (!end) {
        setTimeout(loadLists, guess);
        notify({ kind: 'info', text: text(unknownTexts[kind], { count }) });
        return;
      }
      // With the live connection, the lists load anyway.
      if (!live.isOpen || kind === 'versions') loadLists();
      if (kind === 'turn' || kind === 'join' || kind === 'pdf') return tellPages(kind, count, end, taskId);
      if (!end.isDone && (kind === 'workflow' || kind === 'zones')) return tellRunFailure(kind, end, taskId);
      if (!end.isDone) {
        notify({
          kind: 'alarm',
          text: text(failedTexts[kind], { count }),
          details: end.error || undefined,
          ...taskLink(taskId),
        });
        return;
      }
      if (kind === 'versions') {
        const [root, ...others] = documents ?? [];
        closeGone(others);
        // A visit through Back must resolve the old number to its new
        // document. Leave a newer unsaved edit available for recovery.
        for (const id of others) {
          if (!openDocument(id)?.entries)
            queries.removeQueries({ queryKey: ['document', id], type: 'inactive' });
        }
        if (root !== undefined && selected !== undefined && openDocument(root)?.version === selected)
          chooseVersion(root, undefined);
        return void notify(
          {
            kind: 'good',
            text: text('combine-done', { count }),
            ...(root !== undefined && {
              link: { to: `/documents/${root}/details`, text: text('combine-open') },
            }),
          },
          { isKept: true },
        );
      }
      if (kind === 'zones')
        return void notify({ kind: 'good', text: text('zones-done'), ...taskLink(taskId) }, { isKept: true });
      if (kind === 'workflow')
        return void notify({ kind: 'good', text: text('run-done'), ...taskLink(taskId) }, { isKept: true });
      if (kind === 'read') return void followReadings(app, taskId, count, loadLists);
      if (kind === 'change')
        return void notify({ kind: 'good', text: text('bulk-done', { count }) }, { isKept: true });
      notify(
        {
          kind: 'good',
          // Several of them can be behind the bell, each with its own "Undo".
          text: title === undefined ? text('delete-done', { count }) : text('delete-done-one', { title }),
          link: { to: '/trash', text: text('open-trash') },
          ...(documents && {
            undo: { text: text('undo'), run: () => void restore(app, { ids: documents, title }) },
          }),
        },
        { isKept: true },
      );
    },
  }));
  live.listen({
    onMessage: (message) => operations.hear(message),
    onChange: () => operations.change(),
  });
  return operations;
}

/**
 * How far the server is with reading documents again. The request only makes a task for each document, and these
 * tasks can take hours. Nothing links them with the request, so this finds them by the time: the server makes all
 * of them while the task of the request runs.
 */

import { api, body } from '../../api/client.ts';
import { canPass } from '../../api/failure.ts';
import { answerLimit, whenBack } from '../../api/server-state.ts';
import { LiveText, notify } from '../../notices/store.ts';
import { may } from '../../pages/table.ts';
import type { App } from '../../start/app.tsx';
import { currentMyself } from '../../start/myself.ts';
import type { Translate } from '../../text/catalog.ts';
import type { Exception } from '../../uploads/exceptions.ts';
import { groupsOf, listOf, namedIn, type Titles } from './pages.ts';
import { titlesOf } from './request.ts';

/** Seconds between two questions. */
const pauses = [1, 2, 4, 8, 15, 30];
/** So many failures have their reason in the notice. */
const mostFailures = 100;

/** The time in which the server has made the tasks. */
interface Period {
  date_created_after: string;
  date_created_before: string;
}

/** What the end of all readings was. */
export interface Outcome {
  /** How many could not be read, also the ones that are not in the list. */
  count: number;
  cancelled: number;
  /** With the words of the server as the reason. */
  failed: readonly Exception[];
}

interface Conditions {
  is_complete?: boolean;
  status?: ('failure' | 'revoked')[];
}

async function ask(period: Period, conditions: Conditions) {
  const query = {
    ...period,
    ...conditions,
    task_type: ['reprocess_document' as const],
    page_size: conditions.status ? mostFailures : 1,
  };
  const answer = body(await api.GET('/api/tasks/', { params: { query }, signal: answerLimit() }));
  return 'results' in answer ? answer : { count: 0, results: [] };
}

/** When the task of the request ran. */
async function periodOf(task_id: string): Promise<Period | undefined> {
  const answer = body(
    await api.GET('/api/tasks/', { params: { query: { task_id } }, signal: answerLimit() }),
  );
  const [task] = 'results' in answer ? answer.results : [];
  if (!task?.date_started || !task.date_done) return undefined;
  return { date_created_after: task.date_started, date_created_before: task.date_done };
}

/** Asks again when the server is back. Any other failure is the end, for example a right that is gone. */
async function insist<Answer>(question: () => Promise<Answer>): Promise<Answer> {
  for (;;) {
    try {
      return await question();
    } catch (error) {
      if (!canPass(error)) throw error;
      await whenBack();
    }
  }
}

/**
 * Waits for the last one of `total` readings. Nothing comes back if another number of them began in this time,
 * because somebody else has started some too. Then nobody can say which ones belong to this request.
 */
export async function waitForReadings(
  taskId: string,
  total: number,
  tellDone: (done: number) => void,
): Promise<Outcome | undefined> {
  const period = await insist(() => periodOf(taskId));
  if (!period) return undefined;
  const count = (conditions: Conditions) => insist(() => ask(period, conditions));
  if ((await count({})).count !== total) return undefined;
  for (let turn = 0; ; turn += 1) {
    const { count: waiting } = await count({ is_complete: false });
    if (!waiting) break;
    tellDone(total - waiting);
    const pause = pauses[Math.min(turn, pauses.length - 1)] ?? 30;
    await new Promise((resolve) => setTimeout(resolve, pause * 1000));
  }
  const [failures, cancelled] = await Promise.all([
    count({ status: ['failure'] }),
    count({ status: ['revoked'] }),
  ]);
  const failed = failures.results.flatMap(({ related_document_ids: [id], result_data }) =>
    id === undefined ? [] : { id, reason: String(result_data?.error_message ?? '') },
  );
  return { count: failures.count, cancelled: cancelled.count, failed };
}

/** One line for each reason, with the first documents that have it. */
export function linesOfFailures(
  { count, failed }: Pick<Outcome, 'count' | 'failed'>,
  titles: Titles,
  text: Translate,
): string[] {
  const lines = [...groupsOf(failed)].map(([reason, ids]) => `${listOf(ids, titles, text)}: ${reason}`);
  const more = count - failed.length;
  return more > 0 ? [...lines, text('read-more-failed', { count: more })] : lines;
}

/** Shows how far the readings are, and then how they ended. */
export async function followReadings(
  app: App,
  taskId: string,
  count: number,
  loadLists: () => void,
): Promise<void> {
  const { language } = app;
  const tellUnknown = () =>
    notify({ kind: 'info', text: language.current().text('read-unknown', { count }) }, { isKept: true });
  if (!may(currentMyself(app), 'view_paperlesstask')) return void tellUnknown();
  const wordsFor = (done: number) => language.current().text('read-progress', { done, count });
  const progress = new LiveText(wordsFor(0));
  const endProgress = notify(
    { kind: 'info', text: wordsFor(0), live: progress },
    { isKept: true, stays: true },
  );
  const outcome = await waitForReadings(taskId, count, (done) =>
    progress.set(wordsFor(done), done / count),
  ).catch(() => undefined);
  // A document that was read again has the same time of the last change, so no message says it to an open page.
  loadLists();
  const named = namedIn({ leftOut: outcome?.failed ?? [], withoutBookmarks: [] });
  const titles = await titlesOf(named).catch(() => new Map<number, string>());
  endProgress();
  if (!outcome) return void tellUnknown();
  const { text } = language.current();
  const cancelled = outcome.cancelled ? text('read-cancelled', { count: outcome.cancelled }) : undefined;
  if (!outcome.count) {
    const notice = cancelled
      ? { kind: 'info' as const, text: cancelled }
      : { kind: 'good' as const, text: text('read-done', { count }) };
    return void notify(notice, { isKept: true });
  }
  const lines = [...(cancelled ? [cancelled] : []), ...linesOfFailures(outcome, titles, text)];
  notify({
    kind: 'alarm',
    text: text('read-partly', { count: outcome.count, all: count }),
    details: lines.join('\n') || undefined,
  });
}

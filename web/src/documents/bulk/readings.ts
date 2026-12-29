/**
 * The request starts one reading per document. Only the current attempt counts for its request.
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

/** What the end of all readings was. */
export interface Outcome {
  /** How many could not be read, also the ones that are not in the list. */
  count: number;
  canceled: number;
  /** With the words of the server as the reason. */
  failed: readonly Exception[];
}

interface Conditions {
  is_complete?: boolean;
  status?: ('failure' | 'revoked')[];
}

async function ask(parent_task_id: string, total: number, conditions: Conditions) {
  const query = {
    parent_task_id,
    ...conditions,
    task_type: ['reprocess_document' as const],
    page_size: conditions.status ? mostFailures : 1,
  };
  const answer = body(await api.GET('/api/tasks/', { params: { query }, signal: answerLimit() }));
  if (!('results' in answer) || !Array.isArray(answer.results)) return undefined;
  const { count, results } = answer;
  if (
    !Number.isSafeInteger(count) ||
    count < 0 ||
    count > total ||
    results.length !== Math.min(query.page_size, count)
  )
    return undefined;
  // An older server may ignore a filter on any of the requests.
  for (const row of results) {
    if (row.input_data?.parent_task_id !== parent_task_id || row.result_data?.next_task_id) return undefined;
    if (conditions.status && !conditions.status.some((status) => status === row.status)) return undefined;
    if (conditions.is_complete === false && row.status !== 'pending' && row.status !== 'started')
      return undefined;
  }
  return answer;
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
 * A server that ignores the filter, or a task that someone has removed, cannot tell us the outcome.
 */
export async function waitForReadings(
  taskId: string,
  total: number,
  tellDone: (done: number) => void,
): Promise<Outcome | undefined> {
  const count = (conditions: Conditions) => insist(() => ask(taskId, total, conditions));
  const completeSet = async () => (await count({}))?.count === total;
  if (!(await completeSet())) return undefined;
  for (let turn = 0; ; turn += 1) {
    const waiting = (await count({ is_complete: false }))?.count;
    if (waiting === undefined) return undefined;
    if (!waiting) break;
    tellDone(total - waiting);
    const pause = pauses[Math.min(turn, pauses.length - 1)] ?? 30;
    await new Promise((resolve) => setTimeout(resolve, pause * 1000));
  }
  const [failures, canceled] = await Promise.all([
    count({ status: ['failure'] }),
    count({ status: ['revoked'] }),
  ]);
  if (!failures || !canceled || failures.count + canceled.count > total) return undefined;
  if (!(await completeSet())) return undefined;
  const failed = failures.results.flatMap(({ related_document_ids: [id], result_data }) =>
    id === undefined ? [] : { id, reason: String(result_data?.error_message ?? '') },
  );
  return { count: failures.count, canceled: canceled.count, failed };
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
  const canceled = outcome.canceled ? text('read-canceled', { count: outcome.canceled }) : undefined;
  if (!outcome.count) {
    const notice = canceled
      ? { kind: 'info' as const, text: canceled }
      : { kind: 'good' as const, text: text('read-done', { count }) };
    return void notify(notice, { isKept: true });
  }
  const lines = [...(canceled ? [canceled] : []), ...linesOfFailures(outcome, titles, text)];
  notify({
    kind: 'alarm',
    text: text('read-partly', { count: outcome.count, all: count }),
    details: lines.join('\n') || undefined,
  });
}

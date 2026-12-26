import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { api, body } from '../../api/client.ts';
import { canPass, isAway } from '../../api/failure.ts';
import { answerLimit, whenBack } from '../../api/server-state.ts';
import { detailsOf } from '../../attributes/kinds.ts';
import { notify } from '../../notices/store.ts';
import { may } from '../../pages/table.ts';
import { useFailureText } from '../../parts/message.tsx';
import { type App, useApp } from '../../start/app.tsx';
import { currentMyself } from '../../start/myself.ts';
import { newestTags, TagsUnknown } from '../newest-tags.ts';
import { type Change, hasOtherTags } from './change.ts';
import { type End, Operations } from './operations.ts';
import {
  failuresIn,
  linesOfNotes,
  listOf,
  type Notes,
  namedIn,
  notesFrom,
  type PageChange,
} from './pages.ts';
import { type Again, lookAgain, type Started, startWork, type Target, titlesOf } from './request.ts';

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

type Work = Change | PageChange;

/** What the notices about a change need. */
interface Sent {
  kind: 'change' | PageChange['kind'];
  count: number;
}

const sentOf = (work: Work, count: number): Sent => ({
  kind: work.kind === 'turn' || work.kind === 'join' ? work.kind : 'change',
  count,
});

const waitingTexts = { change: 'bulk-waiting', turn: 'turn-waiting', join: 'join-waiting' } as const;
const failedTexts = { change: 'bulk-failed', turn: 'turn-failed', join: 'join-failed' } as const;
const lostTexts = { change: 'bulk-unanswered', turn: 'turn-unanswered', join: 'join-unanswered' } as const;
const unsureTexts = { turn: 'turn-ended', join: 'join-ended' } as const;
const unknownTexts = { change: 'bulk-unknown', turn: 'turn-unknown', join: 'join-unknown' } as const;

/** Milliseconds. Nobody tells about the end, so the list loads once more after a time. */
const guess = 5000;

function createOperations(app: App): Operations<Sent> {
  const { live, language, queries } = app;
  const loadLists = () => {
    queries.invalidateQueries({ queryKey: ['documents'] });
    queries.invalidateQueries({ queryKey: ['document'] });
  };
  const asks = () => may(currentMyself(app), 'view_paperlesstask');
  /** The new files are ready. The list of the uploads shows how the archive takes them in. */
  const tellPages = async (
    kind: PageChange['kind'],
    count: number,
    end: End,
    taskId: string,
  ): Promise<void> => {
    const notes = end.notes ?? (asks() ? await askForNotes(taskId) : undefined);
    const failures = failuresIn(end.error);
    const leftOut = [...(failures?.failed ?? []), ...(notes?.leftOut ?? [])];
    const all = { leftOut, withoutBookmarks: notes?.withoutBookmarks ?? [] };
    const titles = await titlesOf(namedIn(all)).catch(() => new Map<number, string>());
    const { text } = language.current();
    const lines = [...(failures ? [] : [end.error]), ...linesOfNotes(all, titles, text)];
    if (failures && !notes) lines.push(text('pages-unsure'));
    const details = lines.filter(Boolean).join('\n') || undefined;
    if (failures?.isPart) {
      const names = listOf(
        leftOut.map(({ id }) => id),
        titles,
        text,
        failures.more,
      );
      return void notify({ kind: 'alarm', text: text('turn-partly', { names }), details });
    }
    if (!end.isDone) return void notify({ kind: 'alarm', text: text(failedTexts[kind], { count }), details });
    // A number would be a promise here, and who trusts it deletes a document whose pages are nowhere else.
    if (!notes) return void notify({ kind: 'info', text: text(unsureTexts[kind]) }, { isKept: true });
    const done = count - leftOut.length;
    if (!done) return void notify({ kind: 'alarm', text: text('pages-nothing'), details });
    const words = text(kind === 'turn' ? 'turn-done' : 'join-done', { count: done });
    notify({ kind: done < count ? 'info' : 'good', text: words, details }, { isKept: true });
  };
  const operations = new Operations<Sent>(() => ({
    isLive: () => live.isOpen,
    ask: asks() ? askForEnd : undefined,
    tellWaiting: ({ kind, count }) =>
      notify(
        { kind: 'info', text: language.current().text(waitingTexts[kind], { count }) },
        { isKept: false, stays: true },
      ),
    tellEnd: ({ kind, count }, end, taskId) => {
      const { text } = language.current();
      if (!end) {
        setTimeout(loadLists, guess);
        notify({ kind: 'info', text: text(unknownTexts[kind], { count }) });
        return;
      }
      // With the live connection, the lists load anyway.
      if (!live.isOpen) loadLists();
      if (kind !== 'change') return tellPages(kind, count, end, taskId);
      notify(
        end.isDone
          ? { kind: 'good', text: text('bulk-done', { count }) }
          : { kind: 'alarm', text: text('bulk-failed', { count }), details: end.error || undefined },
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

/** They go on while the user looks at another page. */
let operations: Operations<Sent> | undefined;

type SeenTags = NonNullable<Again['tags']> | undefined;

interface Job {
  /** The dialog that has sent it. */
  dialog: number;
  target: Target;
  work: Work;
  /** For a change of tags: the ones that the user has seen. */
  tags: SeenTags;
  /** An earlier attempt got no answer, so the server can have done the work already. */
  isRepeated: boolean;
}

/** Why the user has to look at the question once more. */
export interface News {
  text:
    | 'bulk-other-number'
    | 'bulk-other-number-repeated'
    | 'bulk-other-tags'
    | 'bulk-other-tags-repeated'
    | 'bulk-tags-unknown'
    | (typeof lostTexts)[Sent['kind']];
  /** The server did not answer. */
  isAlarm: boolean;
  /** It is another one each time. */
  turn: number;
}

/** Sends a change of the selected documents, and asks once more when their number or the tags have changed. */
export function useSending(onStarted: () => void) {
  const app = useApp();
  const queries = useQueryClient();
  const failureText = useFailureText();
  operations ??= createOperations(app);
  const running = operations;
  /** The user can close a dialog before the answer comes. Then a notice says what the dialog cannot. */
  const dialog = useRef(0);
  const isOpen = useRef(false);
  /** The dialog whose request has no answer yet. Its button learns that too late for a quick double click. */
  const sender = useRef<number>(undefined);
  useEffect(
    () => () => {
      isOpen.current = false;
    },
    [],
  );
  const [target, setTarget] = useState<Target>();
  /** What was another one than the user has seen. */
  const [again, setAgain] = useState<Again>();
  const [news, setNews] = useState<News>();
  const tell = (text: News['text'], isAlarm = false) =>
    setNews((before) => ({ text, isAlarm, turn: (before?.turn ?? 0) + 1 }));
  /** Whether an attempt of this dialog got no answer. */
  const [isRepeated, setRepeated] = useState(false);
  const isHere = (job: Job) => isOpen.current && dialog.current === job.dialog;
  const tellFailure = (
    { target: { count }, work, isRepeated }: Job,
    details: string,
    isUnknown = isRepeated,
  ) =>
    notify({
      kind: 'alarm',
      text: app.language
        .current()
        .text((isUnknown ? lostTexts : failedTexts)[sentOf(work, count).kind], { count }),
      ...(!isUnknown && { details }),
    });
  const sending = useMutation({
    mutationFn: async ({ target, work, tags }: Job): Promise<Started> => {
      if (work.kind === 'tag' && tags) {
        // The server goes by the present tree, and a moved tag would go away without a word.
        const now = await newestTags(queries);
        if (hasOtherTags(work.steps, tags, now)) return { ...(await lookAgain(target)), tags: now };
      }
      return startWork(target, work);
    },
    onSuccess: (started, job) => {
      if ('taskId' in started) {
        running.start(started.taskId, sentOf(job.work, job.target.count));
        if (isHere(job)) onStarted();
        return;
      }
      const { count, tags } = started;
      queries.invalidateQueries({ queryKey: ['documents'] });
      if (!isHere(job)) {
        const { text } = app.language.current();
        return tellFailure(job, tags ? text('bulk-closed-tags') : text('bulk-closed-number', { count }));
      }
      setTarget({ ...job.target, count, ...(started.chosen && { chosen: started.chosen }) });
      setAgain((before) => ({ ...before, gone: undefined, ...started }));
      if (tags) return tell(job.isRepeated ? 'bulk-other-tags-repeated' : 'bulk-other-tags');
      tell(job.isRepeated ? 'bulk-other-number-repeated' : 'bulk-other-number');
    },
    onError: (error, job) => {
      if (error instanceof TagsUnknown) {
        // Nobody may read that nothing has changed when an earlier attempt can have done it.
        if (isHere(job)) return tell(job.isRepeated ? lostTexts.change : 'bulk-tags-unknown', true);
        return tellFailure(job, app.language.current().text('bulk-closed-unknown'));
      }
      const isUnknown = isAway(error);
      if (!isHere(job))
        return tellFailure(job, detailsOf(error) || failureText(error), isUnknown || job.isRepeated);
      if (!isUnknown) return;
      setRepeated(true);
      tell(lostTexts[sentOf(job.work, 0).kind], true);
    },
    onSettled: (_answer, _error, { dialog }) => {
      if (sender.current === dialog) sender.current = undefined;
    },
  });
  return {
    target,
    setTarget,
    counts: again?.counts,
    tags: again?.tags,
    news,
    /** The documents that nobody can change any more. */
    gone: again?.gone,
    /** The news have a lost answer, and tags that did not load. */
    error: isAway(sending.error) || sending.error instanceof TagsUnknown ? null : sending.error,
    isBusy: sending.isPending,
    /** A new dialog begins. */
    begin: (first: Target | undefined) => {
      dialog.current += 1;
      isOpen.current = true;
      sending.reset();
      setTarget(first);
      setAgain(undefined);
      setNews(undefined);
      setRepeated(false);
    },
    end: () => {
      isOpen.current = false;
      setTarget(undefined);
    },
    send: (work: Work, to: Target, tags?: SeenTags) => {
      if (sender.current === dialog.current) return;
      sender.current = dialog.current;
      sending.mutate({ dialog: dialog.current, target: to, work, tags, isRepeated });
    },
  };
}

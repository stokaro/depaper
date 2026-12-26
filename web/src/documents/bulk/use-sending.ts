import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { api, body, RequestError } from '../../api/client.ts';
import { answerLimit } from '../../api/server-state.ts';
import { detailsOf } from '../../attributes/kinds.ts';
import { notify } from '../../notices/store.ts';
import { may } from '../../pages/table.ts';
import { useFailureText } from '../../parts/message.tsx';
import { type App, useApp } from '../../start/app.tsx';
import { currentMyself } from '../../start/myself.ts';
import type { Change } from './change.ts';
import { type End, Operations } from './operations.ts';
import { type Again, lookAgain, startChange, type Target } from './request.ts';

/** The answer about a task, if it is at its end. */
async function askForEnd(task_id: string): Promise<End | undefined> {
  const answer = body(
    await api.GET('/api/tasks/', { params: { query: { task_id } }, signal: answerLimit() }),
  );
  const [task] = 'results' in answer ? answer.results : [];
  if (!task || !['success', 'failure', 'revoked'].includes(task.status)) return undefined;
  const error = task.result_data?.error_message;
  return { isDone: task.status === 'success', error: typeof error === 'string' ? error : '' };
}

/** Milliseconds. Nobody tells about the end, so the list loads once more after a time. */
const guess = 5000;

function createOperations(app: App): Operations {
  const { live, language, queries } = app;
  const loadLists = () => {
    queries.invalidateQueries({ queryKey: ['documents'] });
    queries.invalidateQueries({ queryKey: ['document'] });
  };
  const operations = new Operations(() => ({
    isLive: () => live.isOpen,
    ask: may(currentMyself(app), 'view_paperlesstask') ? askForEnd : undefined,
    tellWaiting: (count) =>
      notify(
        { kind: 'info', text: language.current().text('bulk-waiting', { count }) },
        { isKept: false, stays: true },
      ),
    tellEnd: (count, end) => {
      const { text } = language.current();
      if (!end) {
        setTimeout(loadLists, guess);
        notify({ kind: 'info', text: text('bulk-unknown', { count }) });
        return;
      }
      // With the live connection, the lists load anyway.
      if (!live.isOpen) loadLists();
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
let operations: Operations | undefined;

interface Job {
  /** The dialog that has sent it. */
  dialog: number;
  target: Target;
  change: Change;
  /** An earlier attempt got no answer, so the server can have made the change already. */
  isRepeated: boolean;
}

/** Why the user has to look at the question once more. */
export interface News {
  kind: 'other-number' | 'unanswered';
  /** It is another one each time. */
  turn: number;
}

/** Nobody knows whether the server has got the request. */
const isAway = (error: unknown) => error instanceof RequestError && error.kind === 'away';

/** Sends a change of the selected documents, and asks once more when their number has changed. */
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
  /** What the documents had when the number was another one. */
  const [again, setAgain] = useState<Again>();
  const [news, setNews] = useState<News>();
  const tell = (kind: News['kind']) => setNews((before) => ({ kind, turn: (before?.turn ?? 0) + 1 }));
  /** Whether an attempt of this dialog got no answer. */
  const [isRepeated, setRepeated] = useState(false);
  const isHere = (job: Job) => isOpen.current && dialog.current === job.dialog;
  const tellFailure = ({ target: { count }, isRepeated }: Job, details: string, isUnknown = isRepeated) =>
    notify({
      kind: 'alarm',
      text: app.language.current().text(isUnknown ? 'bulk-unanswered' : 'bulk-failed', { count }),
      ...(!isUnknown && { details }),
    });
  const sending = useMutation({
    mutationFn: async ({ target, change }: Job) => {
      try {
        return { taskId: await startChange(target, change) };
      } catch (error) {
        if (!(error instanceof RequestError && error.status === 409)) throw error;
        return { again: await lookAgain(target) };
      }
    },
    onSuccess: ({ taskId, again: found }, job) => {
      if (!found) {
        running.start(taskId, job.target.count);
        if (isHere(job)) onStarted();
        return;
      }
      const { count } = found;
      queries.invalidateQueries({ queryKey: ['documents'] });
      if (!isHere(job)) return tellFailure(job, app.language.current().text('bulk-other-number', { count }));
      setTarget({ ...job.target, count });
      setAgain(found);
      tell('other-number');
    },
    onError: (error, job) => {
      const isUnknown = isAway(error);
      if (!isHere(job))
        return tellFailure(job, detailsOf(error) || failureText(error), isUnknown || job.isRepeated);
      if (!isUnknown) return;
      setRepeated(true);
      tell('unanswered');
    },
    onSettled: (_answer, _error, { dialog }) => {
      if (sender.current === dialog) sender.current = undefined;
    },
  });
  return {
    target,
    setTarget,
    counts: again?.counts,
    news,
    isRepeated,
    /** A lost answer is in the news. */
    error: isAway(sending.error) ? null : sending.error,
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
    send: (change: Change, to: Target) => {
      if (sender.current === dialog.current) return;
      sender.current = dialog.current;
      sending.mutate({ dialog: dialog.current, target: to, change, isRepeated });
    },
  };
}

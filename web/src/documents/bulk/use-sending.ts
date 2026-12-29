import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { ListChanging } from '../../api/all-pages.ts';
import { RequestError } from '../../api/client.ts';
import { isAway, requestDetails } from '../../api/failure.ts';
import { notify } from '../../notices/store.ts';
import { useFailureText } from '../../parts/message.tsx';
import type { QuestionNews } from '../../parts/removal-question.tsx';
import { useApp } from '../../start/app.tsx';
import type { Translate } from '../../text/catalog.ts';
import { newestTags, TagsUnknown } from '../newest-tags.ts';
import { hasOtherTags } from './change.ts';
import { createOperations, failedTexts, lostTexts, type Sent, sentOf } from './ends.ts';
import type { Operations } from './operations.ts';
import { listOf, type Titles } from './pages.ts';
import {
  type Again,
  ListUnknown,
  lookAgain,
  type Started,
  startWork,
  type Target,
  type Work,
} from './request.ts';

/** They go on while the user looks at another page. */
let operations: Operations<Sent> | undefined;

type SeenTags = NonNullable<Again['tags']> | undefined;

interface Job {
  /** The dialog that has sent it. */
  dialog: number;
  target: Target;
  work: Work;
  /** For a change of tags: the ones that the user has seen. */
  tags?: SeenTags;
  onSend?: ((documents: readonly number[]) => void) | undefined;
  /** Of a single document. The notice names it. */
  title?: string | undefined;
  /** An earlier attempt got no answer, so the server can have done the work already. */
  isRepeated: boolean;
}

/** The server refused the removal and the current tree offers no other choice to confirm. */
class TagsBlocked extends Error {}

/** The change never started, even if a later read failed. */
const whyNotSent = (error: unknown) => {
  if (error instanceof TagsBlocked)
    return { here: 'bulk-tags-blocked', closed: 'bulk-tags-blocked' } as const;
  if (error instanceof TagsUnknown)
    return { here: 'bulk-tags-unknown', closed: 'bulk-closed-unknown' } as const;
  if (error instanceof ListChanging)
    return { here: 'bulk-list-changing', closed: 'bulk-closed-changing' } as const;
  if (error instanceof ListUnknown) return { here: 'bulk-list-unknown', closed: 'bulk-closed-list' } as const;
  return undefined;
};

/** Why the user has to look at the question once more. */
export interface News {
  text:
    | 'bulk-other-number'
    | 'bulk-other-number-repeated'
    | 'bulk-other-documents'
    | 'bulk-other-documents-repeated'
    | 'bulk-other-tags'
    | 'bulk-other-tags-repeated'
    | 'bulk-tags-unknown'
    | 'bulk-tags-blocked'
    | 'bulk-list-unknown'
    | 'bulk-list-changing'
    | 'bulk-list-changed'
    | (typeof lostTexts)[Sent['kind']];
  /** The server did not answer. */
  isAlarm: boolean;
  /** It is another one each time. */
  turn: number;
}

/** Sends a change of the selected documents, and asks once more when their number or the tags have changed. */
export function useSending(onStarted: () => void, onAnswer = () => {}) {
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
    mutationFn: async ({ target, work, tags, onSend }: Job): Promise<Started> => {
      if (work.kind === 'tag' && tags) {
        // The server goes by the present tree, and a moved tag would go away without a word.
        const now = await newestTags(queries);
        if (hasOtherTags(work.steps, tags, now)) return { ...(await lookAgain(target)), tags: now };
        try {
          return await startWork(target, work, onSend);
        } catch (error) {
          // A tag can move after the last read. A refusal needs a new
          // question with the current names and counts.
          if (!(error instanceof RequestError) || error.status !== 409) throw error;
          const current = await newestTags(queries);
          if (!hasOtherTags(work.steps, tags, current)) throw new TagsBlocked();
          return { ...(await lookAgain(target)), tags: current };
        }
      }
      return startWork(target, work, onSend);
    },
    onSuccess: (started, job) => {
      onAnswer();
      if ('skipped' in started) {
        notify({ kind: 'info', text: app.language.current().text('zones-skipped') });
        if (isHere(job)) onStarted();
        return;
      }
      if ('taskId' in started) {
        running.start(started.taskId, {
          ...sentOf(job.work, job.target.count),
          documents: started.documents,
          title: job.title,
        });
        if (isHere(job)) onStarted();
        return;
      }
      const { count, tags, ids, state } = started;
      const hasOthers = !!(started.came?.length || started.left?.length);
      queries.invalidateQueries({ queryKey: ['documents'] });
      if (!isHere(job)) {
        const { text } = app.language.current();
        if (tags) return tellFailure(job, text('bulk-closed-tags'));
        return tellFailure(
          job,
          hasOthers ? text('bulk-closed-documents') : text('bulk-closed-number', { count }),
        );
      }
      setTarget({ ...job.target, count, ids, state, ...(started.chosen && { chosen: started.chosen }) });
      setAgain((before) => ({ ...before, gone: undefined, came: undefined, left: undefined, ...started }));
      if (tags) return tell(job.isRepeated ? 'bulk-other-tags-repeated' : 'bulk-other-tags');
      if (hasOthers) return tell(job.isRepeated ? 'bulk-other-documents-repeated' : 'bulk-other-documents');
      tell(job.isRepeated ? 'bulk-other-number-repeated' : 'bulk-other-number');
    },
    onError: (error, job) => {
      const before = whyNotSent(error);
      if (before) {
        // Nobody may read that nothing has changed when an earlier attempt can have done it.
        const { kind } = sentOf(job.work, 0);
        if (isHere(job)) return tell(job.isRepeated ? lostTexts[kind] : before.here, true);
        return tellFailure(job, app.language.current().text(before.closed));
      }
      const isUnknown = isAway(error);
      if (!isHere(job))
        return tellFailure(job, requestDetails(error, failureText(error)), isUnknown || job.isRepeated);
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
    /** How the documents differ from the ones of the question before. */
    difference: again,
    /** The news have a lost answer, and tags that did not load. */
    error: isAway(sending.error) || whyNotSent(sending.error) ? null : sending.error,
    isBusy: sending.isPending,
    isBlocked: sending.error instanceof TagsBlocked,
    /** The page knows the documents of the whole list. If the user has seen others, the question says so. */
    list: ({ ids, state, other }: { ids: readonly number[]; state: string; other: Again | undefined }) => {
      setTarget((before) => before && { ...before, ids, state, count: ids.length });
      if (!other) return;
      setAgain((before) => ({ ...before, ...other }));
      tell('bulk-list-changed');
    },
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
    /** `onSend` gets the documents right before the request, also when the dialog is closed by then. */
    send: (work: Work, to: Target, more: Pick<Job, 'tags' | 'onSend' | 'title'> = {}) => {
      if (sender.current === dialog.current) return;
      sender.current = dialog.current;
      sending.mutate({ dialog: dialog.current, target: to, work, ...more, isRepeated });
    },
  };
}

/** The news in words, for the question in the dialog. */
export function newsFor(
  { news, difference, target }: Pick<ReturnType<typeof useSending>, 'news' | 'difference' | 'target'>,
  titles: Titles,
  text: Translate,
): QuestionNews | undefined {
  if (!news) return undefined;
  const words = [text(news.text, { count: target?.count ?? 0 })];
  const { gone, came, left, titles: more = [] } = difference ?? {};
  const all = new Map([...titles, ...more]);
  const say = (id: 'bulk-gone' | 'bulk-came' | 'bulk-left', ids: readonly number[] | undefined) =>
    ids?.length && words.push(text(id, { names: listOf(ids, all, text) }));
  say('bulk-gone', gone);
  say('bulk-came', came);
  say('bulk-left', left);
  return { count: news.turn, text: words.join(' '), isAlarm: news.isAlarm };
}

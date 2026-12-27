import { type QueryClient, useMutation, useQueries, useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { RequestError } from '../api/client.ts';
import { isAway, requestDetails } from '../api/failure.ts';
import { olderCopiesQuery } from '../api/queries.ts';
import { pageFrom, withPage } from '../documents/list-address.ts';
import { useKeys } from '../keys/use-keys.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { useIsHere } from '../parts/here.ts';
import { DownIcon, UpIcon } from '../parts/icons.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { Action, MenuOf } from '../parts/menu.tsx';
import { EmptyState, Failure, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { Pager } from '../parts/pager.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { useRowSelection } from '../parts/row-selection.ts';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { Tabs } from '../parts/tabs.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import {
  countOfFilters,
  filtersFrom,
  type Group,
  groupFrom,
  groups,
  hasFilters,
  parametersOf,
  withFilters,
  withGroup,
  withoutTaskNumber,
} from './address.ts';
import { Entry, type EntryActions } from './entry.tsx';
import {
  countsQuery,
  dismiss,
  type Ended,
  inOverview,
  loadTasksAgain,
  onPage,
  readEnded,
  type Task,
  tasksQuery,
} from './requests.ts';
import { canGo, hasFailed, newDocumentOf, numbersOf } from './task.ts';
import { TaskFilterFields } from './task-filters.tsx';
import styles from './tasks-page.module.css';

/** Milliseconds between two questions. */
const pause = 5000;
/** Milliseconds. Nobody can see so quickly that the list has moved. */
const reaction = 400;

const titles = {
  needs_attention: 'tasks-attention',
  in_progress: 'tasks-progress',
  completed: 'tasks-completed',
} as const satisfies Record<Group, string>;

const none: Task[] = [];

/** What a question is about: some entries that are on the page, or everything that the filters find. */
type Asked = { ids: number[]; failed: number } | { ended: Ended };

export function TasksPage() {
  const { text } = useLanguage();
  const failureText = useFailureText();
  const queries = useQueryClient();
  const [address, setAddress] = useSearchParams();
  const isHere = useIsHere('/tasks', false);
  const myself = useMyself();
  const mayDismiss = may(myself, 'change_paperlesstask');

  // The number from another program becomes a filter, so that a reload or a bookmark later is no surprise.
  useEffect(() => {
    const next = withoutTaskNumber(address);
    if (next && isHere()) setAddress(next, { replace: true });
  }, [address, isHere, setAddress]);

  const [filters, shown, page] = [filtersFrom(address), groupFrom(address), pageFrom(address)];
  const parameters = parametersOf(filters);
  const [isLive, setLive] = useState(true);
  const again = { refetchInterval: isLive && pause };
  const counts = useQuery({ ...countsQuery(parameters), ...again }).data;
  const visible = groups.filter((group) => !shown || group === shown);
  const lists = useQueries({
    queries: visible.map((group) => ({
      ...tasksQuery(group, parameters, shown ? page : 1, shown ? onPage : inOverview),
      ...again,
    })),
  });
  const entries = lists.flatMap(({ data }) => data?.entries ?? none);
  const imported = entries.map(newDocumentOf).filter((id) => id !== undefined);
  const { data: olderCopies } = useQuery({
    ...olderCopiesQuery(imported),
    enabled: imported.length > 0 && may(myself, 'view_document'),
  });
  const isEmpty = lists.every(({ data, isPlaceholderData }) => data?.count === 0 && !isPlaceholderData);
  const isPending = lists.every((list) => list.isPending);
  const failed = lists.find((list) => list.isError);
  const isBeyond = page > 1 && failed?.error instanceof RequestError && failed.error.kind === 'missing';
  useEffect(() => {
    if (isBeyond && isHere()) setAddress((current) => withPage(current, 1), { replace: true });
  }, [isBeyond, isHere, setAddress]);

  /** New entries push the others down. Whoever clicks at this moment has meant the entry that was there before. */
  const places = useRef({ ids: '', movedAt: Number.NEGATIVE_INFINITY });
  const ids = entries.map(({ id }) => id).join();
  useLayoutEffect(() => {
    const { ids: before, movedAt } = places.current;
    if (ids !== before) places.current = { ids, movedAt: before ? performance.now() : movedAt };
  }, [ids]);

  const selection = useRowSelection(entries.filter(canGo).map(({ id }) => id));
  const { ids: chosen } = selection;
  const [open, setOpen] = useState<readonly number[]>([]);
  const dismissal = useDismissal(queries);
  const { mutate: send } = dismissal;
  const actions: EntryActions = {
    onDismiss: useCallback(
      (task: Task, isPointed: boolean) => {
        if (isPointed && performance.now() - places.current.movedAt < reaction) return;
        ignoreSecondClick();
        send({ ids: [task.id], failed: 0 });
      },
      [send],
    ),
    onChoose: selection.choose,
    onOpen: useCallback(
      (id: number, isOpen: boolean) =>
        setOpen((before) => (isOpen ? [...before, id] : before.filter((one) => one !== id))),
      [],
    ),
  };

  const [asked, setAsked] = useState<Asked>();
  const [isAsking, setAsking] = useState(false);
  const [isCounting, setCounting] = useState(false);
  const ask = (question: Asked) => {
    ignoreSecondClick();
    setAsked(question);
    setAsking(true);
  };
  const askForChosen = () => {
    const failed = entries.filter((task) => chosen.includes(task.id) && hasFailed(task)).length;
    // One entry needs no question. It has a button of its own for that too.
    if (chosen.length === 1) send({ ids: chosen, failed });
    else ask({ ids: chosen, failed });
  };
  const askForAll = async () => {
    const { search } = location;
    setCounting(true);
    try {
      const ended = await readEnded(shown, parameters);
      // With other filters now, the question would be about entries that are not on the page.
      if (!isHere() || location.search !== search) return;
      if (ended.count) ask({ ended });
      else void loadTasksAgain(queries);
    } catch (failure) {
      notify({ kind: 'alarm', text: failureText(failure) });
    } finally {
      setCounting(false);
    }
  };

  const goTo = (next: number) => setAddress((before) => withPage(before, next));
  const count = shown ? (lists[0]?.data?.count ?? 0) : 0;
  const pages = Math.ceil(count / onPage);
  useKeys(text('title-tasks'), [
    { key: 'Escape', meaning: text('select-nothing'), run: selection.clear },
    { key: 'Mod+Forward', meaning: text('next-page'), run: () => page < pages && goTo(page + 1) },
    { key: 'Mod+Back', meaning: text('previous-page'), run: () => page > 1 && goTo(page - 1) },
  ]);

  const focus = useFocusStays();
  const selectable = entries.filter(canGo).length;
  const isBusy = dismissal.isPending || isCounting;
  /** A search for one number finds one entry, and it has its own button. */
  const hasAll = !(filters.text && filters.place === 'id');
  const ended =
    counts && shown !== 'in_progress'
      ? (shown === 'completed' ? 0 : counts.needs_attention) +
        (shown === 'needs_attention' ? 0 : counts.completed)
      : 0;
  const to = (group: Group | undefined) => `/tasks?${withGroup(address, group)}`;
  const tab = (group: Group | undefined, name: string, amount: number | undefined) => (
    <Link key={name} to={to(group)} {...(shown === group && { 'aria-current': 'page' })}>
      {amount === undefined ? name : text('tasks-tab', { name, count: amount })}
    </Link>
  );
  // On a phone, the tasks come first, and what narrows and changes the list is behind two buttons.
  const isPhone = useNarrow('phone');
  const [showsFilters, setShowsFilters] = useState(false);
  const folded = isPhone && !showsFilters;
  const orders =
    mayDismiss && ended > 0
      ? [
          {
            id: 'choose',
            name: text('tasks-choose-shown', { count: selectable }),
            isPossible: !isBusy && selectable > 0 && chosen.length !== selectable,
            run: () => selection.onKeys('all'),
          },
          {
            id: 'chosen',
            name: text('tasks-dismiss-chosen', { count: chosen.length }),
            isPossible: !isBusy && chosen.length > 0,
            run: askForChosen,
          },
          ...(hasAll
            ? [
                {
                  id: 'all',
                  name: text('tasks-dismiss-all', { count: ended }),
                  isPossible: !isBusy,
                  run: askForAll,
                },
              ]
            : []),
        ]
      : [];
  const live = (
    <span className={styles.live}>
      <CheckField label={text('tasks-live')} value={isLive} onChange={setLive} />
    </span>
  );
  return (
    <Page title={text('title-tasks')}>
      <Tabs label={text('title-tasks')}>
        {tab(undefined, text('tasks-all'), counts?.all)}
        {groups.map((group) => tab(group, text(titles[group]), counts?.[group]))}
      </Tabs>
      {isPhone && (
        <div className={styles.tools}>
          <ActionButton aria-expanded={showsFilters} onPress={() => setShowsFilters(!showsFilters)}>
            {text('filters-in-use', { count: countOfFilters(filters) })}
            {showsFilters ? <UpIcon /> : <DownIcon />}
          </ActionButton>
          {orders.length > 0 && (
            <MenuOf
              aria-label={text('bulk-more')}
              button={
                <ActionButton>
                  {text('bulk-more')}
                  <DownIcon />
                </ActionButton>
              }
              disabledKeys={orders.filter(({ isPossible }) => !isPossible).map(({ id }) => id)}
            >
              {orders.map(({ id, name, run }) => (
                <Action key={id} id={id} onAction={run}>
                  {name}
                </Action>
              ))}
            </MenuOf>
          )}
        </div>
      )}
      <div hidden={folded}>
        <TaskFilterFields
          filters={filters}
          folded={folded}
          pause={again.refetchInterval}
          onChange={(changes) => setAddress((before) => withFilters(before, changes), { replace: true })}
        />
      </div>
      {!isPhone && (
        <div className={styles.tools}>
          {orders.map(({ id, name, isPossible, run }) => (
            <ActionButton key={id} isDisabled={!isPossible} onPress={run}>
              {name}
            </ActionButton>
          ))}
          {live}
        </div>
      )}
      {failed && !isBeyond && (
        <Failure error={failed.error} onRetry={() => lists.forEach((list) => void list.refetch())} />
      )}
      {isPending && !failed && <Loading />}
      {isEmpty && (
        <EmptyState title={text(hasFilters(filters) ? 'tasks-no-match' : 'tasks-none')}>
          <p>{text(hasFilters(filters) ? 'tasks-no-match-help' : 'tasks-none-help')}</p>
        </EmptyState>
      )}
      <section {...focus} aria-label={text('tasks-list')} className={styles.groups}>
        {visible.map((group, index) => {
          const { data, isPlaceholderData = false } = lists[index] ?? {};
          if (!data?.count) return null;
          const title = text(titles[group]);
          const numbers = numbersOf(data.entries);
          return (
            <section key={group} aria-label={title} aria-busy={isPlaceholderData} className={styles.group}>
              {!shown && <h2>{title}</h2>}
              <ul className={styles.list}>
                {data.entries.map((task) => (
                  <Entry
                    key={task.id}
                    task={task}
                    isChosen={chosen.includes(task.id)}
                    isOpen={open.includes(task.id)}
                    olderCopy={olderCopies?.get(task.related_document_ids[0] ?? 0)}
                    number={numbers.get(task.id)}
                    {...actions}
                    onDismiss={mayDismiss ? actions.onDismiss : undefined}
                  />
                ))}
              </ul>
              {!shown && data.count > data.entries.length && (
                <Link to={to(group)}>{text('tasks-show-all', { group, count: data.count })}</Link>
              )}
            </section>
          );
        })}
      </section>
      {shown && <Pager page={page} pages={pages} onPage={goTo} />}
      {isPhone && live}
      <Question
        asked={asked}
        isOpen={isAsking}
        onClose={() => setAsking(false)}
        onConfirm={(question) => {
          setAsking(false);
          send(question);
        }}
      />
    </Page>
  );
}

/** Hides entries. The page can be another one when the answer comes, so a notice says the end. */
function useDismissal(queries: QueryClient) {
  const { language } = useApp();
  const failureText = useFailureText();
  return useMutation({
    mutationFn: (asked: Asked) =>
      dismiss('ended' in asked ? { all: true, filters: asked.ended.filters } : { tasks: asked.ids }),
    onSuccess: (count) => {
      if (count > 1) notify({ kind: 'good', text: language.current().text('tasks-gone', { count }) });
    },
    onError: (error) => {
      const { text } = language.current();
      const isUnknown = !(error instanceof RequestError) || isAway(error);
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'tasks-dismiss-open' : 'tasks-dismiss-failed'),
        details: requestDetails(error, failureText(error)),
      });
    },
    onSettled: () => loadTasksAgain(queries),
  });
}

function Question({
  asked,
  isOpen,
  onClose,
  onConfirm,
}: {
  /** It stays while the dialog goes away. */
  asked: Asked | undefined;
  isOpen: boolean;
  onClose: () => void;
  onConfirm: (asked: Asked) => void;
}) {
  const { text } = useLanguage();
  if (!asked) return null;
  const { count, failed } =
    'ended' in asked ? asked.ended : { count: asked.ids.length, failed: asked.failed };
  return (
    <RemovalQuestion
      title={text('tasks-ask')}
      confirm={text('tasks-ask-confirm')}
      isOpen={isOpen}
      onClose={onClose}
      onConfirm={() => onConfirm(asked)}
    >
      <p>{text('tasks-ask-count', { count })}</p>
      {failed > 0 && <p>{text('tasks-ask-failed', { count: failed })}</p>}
      <p>{text('tasks-ask-help')}</p>
    </RemovalQuestion>
  );
}

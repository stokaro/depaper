import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import { taskCountsQuery } from '../api/queries.ts';
import type { components } from '../api/schema.ts';
import { useServerDay } from '../documents/server-day.ts';
import { may } from '../pages/table.ts';
import { useApp, useMyself, usePreference } from '../start/app.tsx';
import { unnoticed } from '../start/failing.ts';
import { seldom } from '../start/loader.ts';

/**
 * When the page asks for the numbers in the navigation. This is a part of the start, so the rules of the views are
 * not here: `count-views.ts` comes with the first question.
 */

/** The parts of a view that say which documents it has. */
export type CountedView = Pick<
  components['schemas']['SavedView'],
  'id' | 'filter_rules' | 'sort_field' | 'sort_reverse'
>;

export interface ViewCounts {
  /** By the ID of the view. A view without a number is missing. */
  counts: Readonly<Record<string, number>>;
  /** Milliseconds until a view without a number can be asked alone. */
  next: number;
}

/** The numbers of the views begin with this key. */
export const viewNumbers = 'view-numbers';

/** Milliseconds between two looks while no message says what changes. */
const withoutMessages = 60_000;
/** Milliseconds between two looks whether the page has its own data. */
const look = 250;

let changedAt = Number.NEGATIVE_INFINITY;

/** Documents have changed. The next answer has new numbers. */
export const numbersChanged = (): void => {
  changedAt = Date.now();
};

let quietUntil = Number.NEGATIVE_INFINITY;
/** Milliseconds from the end of the last round to the next one. */
let rest = 0;

/** Milliseconds until the page may ask again. This counts for each round, also for the first one of the page. */
export const untilNumbers = (): number => quietUntil - Date.now();

/**
 * The numbers from before a change of the views, until the new ones are there. A view with other filters has another
 * number, so it has none until then.
 */
export function stillRight(
  known: ViewCounts,
  before: readonly CountedView[],
  now: readonly CountedView[],
): ViewCounts {
  const same = new Set(before.map((view) => JSON.stringify(view)));
  const counts = now.flatMap((view) => {
    const { [view.id]: count } = known.counts;
    return count !== undefined && same.has(JSON.stringify(view)) ? [[view.id, count]] : [];
  });
  return { ...known, counts: Object.fromEntries(counts) };
}

let isStarted = false;

/** The page itself comes first. After that, this stays true, also for a menu that opens later. */
function useStarted(): boolean {
  const queries = useQueryClient();
  const [isReady, setReady] = useState(isStarted);
  useEffect(() => {
    if (isReady) return;
    const timer = setInterval(() => {
      if (queries.isFetching()) return;
      isStarted = true;
      setReady(true);
    }, look);
    return () => clearInterval(timer);
  }, [isReady, queries]);
  return isReady;
}

const subscribeToSight = (listener: () => void) => {
  document.addEventListener('visibilitychange', listener);
  return () => document.removeEventListener('visibilitychange', listener);
};

/** Whether somebody can see the numbers, and whether messages say when they change. */
function useAsking() {
  const { live } = useApp();
  const isReady = useStarted();
  const isInSight = useSyncExternalStore(subscribeToSight, () => !document.hidden);
  const subscribe = useCallback((listener: () => void) => live.listen({ onChange: listener }), [live]);
  const hasMessages = useSyncExternalStore(subscribe, () => live.isOpen);
  return { isAsking: isReady && isInSight, hasMessages };
}

let countedDay = '';

/** The number of documents of each view that has one, by the ID of the view. */
export function useViewNumbers(views: readonly CountedView[]): Readonly<Record<string, number>> {
  const isWanted = usePreference('saved_views.sidebar_views_show_count');
  const { isAsking, hasMessages } = useAsking();
  // "Today" is another list tomorrow.
  const day = useServerDay();
  const counted = useMemo(
    () =>
      views.map(({ id, filter_rules, sort_field, sort_reverse }) => ({
        id,
        filter_rules,
        sort_field,
        sort_reverse,
      })),
    [views],
  );
  const { data, isError } = useQuery({
    queryKey: [viewNumbers, day, counted] as const,
    queryFn: async ({ signal }) => {
      if (countedDay && day !== countedDay) numbersChanged();
      countedDay = day;
      const { countViews } = await import('./count-views.ts');
      const start = Date.now();
      try {
        return await countViews(counted, changedAt, signal);
      } finally {
        rest = seldom(Date.now() - start);
        quietUntil = Date.now() + rest;
      }
    },
    enabled: isWanted && isAsking && counted.length > 0,
    meta: unnoticed,
    retry: false,
    // A message makes them old, and without messages the time does.
    staleTime: () => (hasMessages ? Number.POSITIVE_INFINITY : Math.max(withoutMessages, rest)),
    // The numbers of the other views stay while a new view gets its own.
    placeholderData: (known, query) => known && stillRight(known, query?.queryKey[2] ?? [], counted),
    refetchInterval: ({ state }) => {
      const next = (state.data?.next ?? Number.POSITIVE_INFINITY) + look;
      const pause = Math.min(hasMessages ? Number.POSITIVE_INFINITY : Math.max(withoutMessages, rest), next);
      return Number.isFinite(pause) ? pause : false;
    },
  });
  // After a failure, nobody knows whether the old ones are still right.
  return data && isWanted && !isError ? data.counts : {};
}

/** How many tasks have failed and wait for somebody. Nothing without the right to see tasks. */
export function useTasksNumber(): number {
  const mayLook = may(useMyself(), 'view_paperlesstask');
  const { isAsking } = useAsking();
  // No message comes when another task fails, or when somebody dismisses one in another tab.
  const interval = { staleTime: withoutMessages, refetchInterval: withoutMessages, meta: unnoticed };
  const { data, isError } = useQuery({ ...taskCountsQuery, ...interval, enabled: mayLook && isAsking });
  return isError ? 0 : (data?.needs_attention ?? 0);
}

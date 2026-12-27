import type { QueryClient } from '@tanstack/react-query';
import { api, body } from '../api/client.ts';
import { answerLimit } from '../api/server-state.ts';
import { type Filters, filtersFrom, membersOf, orderFrom } from '../documents/list-address.ts';
import { keyOfList, Numbers } from './numbers.ts';
import { savedAddress, type View } from './state.ts';
import { type CountedView, type ViewCounts, viewNumbers } from './use-numbers.ts';

/** One for the page, so that it remembers what is slow while the menu on a phone is closed. */
const numbers = new Numbers(async (lists, signal) => {
  const limited = AbortSignal.any([signal, answerLimit()]);
  const filters = lists.map((list) => ({ ...list }));
  return body(await api.POST('/api/documents/counts/', { body: { filters }, signal: limited })).counts;
});

/** The list of a view that nobody has changed. */
export function listOfView(view: CountedView): Filters {
  const address = savedAddress(view);
  return membersOf(filtersFrom(address), orderFrom(address));
}

/** Asks the server for the numbers of these views. After `changedAt`, each older number can be wrong. */
export async function countViews(
  views: readonly CountedView[],
  changedAt: number,
  signal: AbortSignal,
): Promise<ViewCounts> {
  const lists = views.map(listOfView);
  numbers.changedSince(changedAt);
  const counts = await numbers.round(lists, signal);
  return {
    counts: Object.fromEntries(
      views.flatMap(({ id }, index) => {
        const { [keyOfList(lists[index] ?? {})]: count } = counts;
        return count === undefined ? [] : [[id, count]];
      }),
    ),
    next: numbers.next(lists),
  };
}

/** The page of a view has the number already. `askedAt` is the time when it began to ask for its list. */
export function tellNumber(queries: QueryClient, view: View, count: number, askedAt: number): void {
  if (!numbers.tell(listOfView(view), count, askedAt)) return;
  for (const { queryKey, state } of queries.getQueryCache().findAll({ queryKey: [viewNumbers] })) {
    // After a failure, the other numbers are not right, so they do not come back with this one.
    if (state.status !== 'success') continue;
    queries.setQueryData<ViewCounts>(
      queryKey,
      (known) => known && { ...known, counts: { ...known.counts, [view.id]: count } },
      { updatedAt: state.dataUpdatedAt },
    );
    // The other numbers are as old as before. In a hidden tab, they can wait for a new question.
    if (state.isInvalidated) void queries.invalidateQueries({ queryKey, exact: true, refetchType: 'none' });
  }
}

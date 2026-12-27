import type { Query, QueryClient } from '@tanstack/react-query';
import { canPass } from '../api/failure.ts';
import { isJustNow, setFailing } from '../api/server-state.ts';

const hasFailed = ({ state: { error } }: Query): boolean => canPass(error);

/**
 * For the `meta` of a query that nobody misses, such as a number in the navigation. When it fails, it is asked for
 * again together with the others, but the page does not say that something is missing.
 */
export const unnoticed = { isUnnoticed: true };

/**
 * Tells the frame which queries of the open page have no answer. When the user leaves a page or changes a
 * filter, the old query loses its last observer. Nobody asks for it any more, so it does not count. The same is
 * true for a query that is not in the cache any more.
 */
export function watchQueries(queries: QueryClient): void {
  queries.getQueryCache().subscribe((event) => {
    const { query } = event;
    if (event.type === 'removed' || !query.isActive()) return setFailing(query);
    // Without data, a query forgets its error as soon as it is asked again. So only the end of a question counts.
    if (event.type !== 'updated' || !['error', 'success'].includes(event.action.type)) return;
    setFailing(query, hasFailed(query) ? (query.meta?.isUnnoticed ? 'quiet' : 'page') : undefined);
  });
}

/**
 * Asks again for everything on the open page that has failed before this moment. A question that is still on its
 * way goes on. Otherwise a slow answer would never arrive.
 */
export const askFailedQueries = (queries: QueryClient): Promise<void> =>
  queries.refetchQueries({
    type: 'active',
    predicate: (query) =>
      hasFailed(query) && query.state.fetchStatus === 'idle' && !isJustNow(query.state.errorUpdatedAt),
  });

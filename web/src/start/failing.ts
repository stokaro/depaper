import type { Query, QueryClient } from '@tanstack/react-query';
import { isAway } from '../api/failure.ts';
import { setFailing } from '../api/server-state.ts';

export const hasNoAnswer = ({ state: { error } }: Query): boolean => isAway(error);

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
    setFailing(query, hasNoAnswer(query) ? 'page' : undefined);
  });
}

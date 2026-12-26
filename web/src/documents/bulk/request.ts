import { queryOptions } from '@tanstack/react-query';
import { api, body, type Counts } from '../../api/client.ts';
import { matchingIds } from '../../api/queries.ts';
import { answerLimit } from '../../api/server-state.ts';
import type { Filters } from '../list-address.ts';
import type { Chosen } from '../selection/selection.ts';
import { bodyOf, type Change } from './change.ts';

/** The documents of one change. A later click in the list does not change them. */
export interface Target {
  chosen: Chosen;
  /** From `membersOf`, for a choice of the whole list. */
  filters: Filters;
  /** The number that the user has seen. */
  count: number;
}

const documentsOf = ({ chosen: { isAll, ids }, filters }: Omit<Target, 'count'>) =>
  isAll ? { all: true, filters, excluded_documents: [...ids] } : { documents: [...ids] };

/** How many of these documents have each tag, each correspondent, and so on. */
const countsOf = async (target: Omit<Target, 'count'>, signal: AbortSignal): Promise<Counts> =>
  body(await api.POST('/api/documents/selection_data/', { body: documentsOf(target), signal }));

export const selectionQuery = (target: Omit<Target, 'count'>) =>
  queryOptions({
    queryKey: ['documents', 'selection', documentsOf(target)],
    queryFn: ({ signal }) => countsOf(target, signal),
  });

/** Starts the work on the server, and returns the number of its task. */
export async function startChange(target: Target, change: Change): Promise<string> {
  const { task_id } = body(
    await api.POST('/api/documents/bulk_edit/', {
      body: {
        ...documentsOf(target),
        ...(target.chosen.isAll && { expected_count: target.count }),
        ...bodyOf(change),
        from_webui: true,
      },
    }),
  );
  return task_id;
}

/** The number of documents now. */
async function numberOf({ chosen: { isAll, ids }, filters }: Target): Promise<number> {
  if (!isAll) return ids.size;
  const query = { ...filters, page_size: 1, fields: 'id' };
  const [{ count }, excluded] = await Promise.all([
    api.GET('/api/documents/', { params: { query } }).then(body),
    ids.size ? matchingIds(filters, [...ids]) : [],
  ]);
  return count - excluded.length;
}

/** The selection as it is now: the number of documents, and what they have. */
export interface Again {
  count: number;
  counts: Counts;
}

export async function lookAgain(target: Target): Promise<Again> {
  const [count, counts] = await Promise.all([numberOf(target), countsOf(target, answerLimit())]);
  return { count, counts };
}

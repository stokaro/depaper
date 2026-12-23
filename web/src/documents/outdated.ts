import type { Document } from '../api/client.ts';
import type { ListState } from '../api/queries.ts';

export interface List {
  count: number;
  results: Pick<Document, 'id' | 'modified'>[];
}

/** Whether something has changed between the answer with the list and the one with its state. */
export function isOutdated({ count, results }: List, state: ListState): boolean {
  const newest = results.find(({ id }) => id === state.id);
  return count !== state.count || (!!newest && newest.modified !== state.modified);
}

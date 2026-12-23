import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useEffectEvent, useRef } from 'react';
import { type ListState, listStateQuery } from '../api/queries.ts';
import type { Filters } from './list-address.ts';
import { isOutdated, type List } from './outdated.ts';

/**
 * Loads the list again when somebody has added, changed or removed one of its documents.
 * It begins when the list is here, so that a busy server gets one question and not two.
 */
export function useFreshList(filters: Filters, list: List | undefined): void {
  const queries = useQueryClient();
  const { data: state } = useQuery({ ...listStateQuery(filters), enabled: !!list });
  const key = JSON.stringify(filters);
  const last = useRef<{ key: string; state: ListState }>(undefined);
  const compare = useEffectEvent((now: ListState) => {
    const { current: before } = last;
    last.current = { key, state: now };
    const hasChanged = before?.key === key ? before.state !== now : !!list && isOutdated(list, now);
    if (hasChanged) queries.invalidateQueries({ queryKey: ['documents'] });
  });
  // The key counts too: two lists can have the same state.
  // biome-ignore lint/correctness/useExhaustiveDependencies: see above
  useEffect(() => {
    if (state) compare(state);
  }, [key, state]);
}

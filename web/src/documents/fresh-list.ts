import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';
import { listStateQuery } from '../api/queries.ts';
import type { Filters } from './list-address.ts';

/** Loads the list again when somebody has added, changed or removed one of its documents. */
export function useFreshList(filters: Filters, isOn = true): void {
  const queries = useQueryClient();
  const { data } = useQuery({ ...listStateQuery(filters), enabled: isOn });
  const key = JSON.stringify(filters);
  const last = useRef({ key, data });
  useEffect(() => {
    if (data === undefined) return;
    const { key: lastKey, data: lastData } = last.current;
    last.current = { key, data };
    if (lastKey === key && lastData !== undefined && lastData !== data)
      queries.invalidateQueries({ queryKey: ['documents'] });
  }, [queries, key, data]);
}

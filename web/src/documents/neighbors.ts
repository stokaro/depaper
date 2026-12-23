import { useQuery } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { documentsQuery } from '../api/queries.ts';
import { usePreference } from '../start/app.tsx';
import { useFreshList } from './fresh-list.ts';
import { filtersFrom, orderFrom, orderText, pageFrom, searchText, withPage } from './list-address.ts';

/** A document next to this one, and the query of the list page that has it. */
export interface Neighbor {
  id: number;
  list: string;
}

export interface Neighbors {
  previous?: Neighbor | undefined;
  next?: Neighbor | undefined;
  /** The place in the list, from 1. It is missing when the document is no longer in the list. */
  position?: number | undefined;
  count?: number | undefined;
}

/**
 * Finds the documents before and behind this one in the list that the user
 * came from. A save can take the document out of the list, for example when it
 * leaves the inbox. The next one is then the one that stands in its place.
 */
export function useNeighbors(id: number, list: string | undefined): Neighbors {
  const pageSize = usePreference('documentListSize');
  const address = useMemo(() => new URLSearchParams(list), [list]);
  const page = pageFrom(address);
  const question = useMemo(() => {
    const order = orderFrom(address);
    return { filters: filtersFrom(address), ordering: order && orderText(order), pageSize };
  }, [address, pageSize]);
  const isOn = list !== undefined;
  const load = { placeholderData: undefined, staleTime: 5000 };
  const { data } = useQuery({ ...documentsQuery({ ...question, page }), ...load, enabled: isOn });
  useFreshList(question.filters, data);

  const found = data?.results.findIndex((document) => document.id === id) ?? -1;
  const [last, setLast] = useState<number>();
  if (found >= 0 && found !== last) setLast(found);
  const index = found >= 0 ? found : last;
  const after = found >= 0 ? found + 1 : index;
  const pages = data ? Math.ceil(data.count / pageSize) : 0;

  const needsPrevious = isOn && index === 0 && page > 1;
  const needsNext = isOn && !!data && after !== undefined && after >= data.results.length && page < pages;
  const previousPage = useQuery({
    ...documentsQuery({ ...question, page: page - 1 }),
    ...load,
    enabled: needsPrevious,
  });
  const nextPage = useQuery({
    ...documentsQuery({ ...question, page: page + 1 }),
    ...load,
    enabled: needsNext,
  });

  if (!data || index === undefined || after === undefined) return {};
  const neighbor = (one: { id: number } | undefined, on: number): Neighbor | undefined =>
    one && one.id !== id ? { id: one.id, list: searchText(withPage(address, on)) } : undefined;
  return {
    previous: needsPrevious
      ? neighbor(previousPage.data?.results.at(-1), page - 1)
      : neighbor(index > 0 ? data.results[index - 1] : undefined, page),
    next: needsNext ? neighbor(nextPage.data?.results[0], page + 1) : neighbor(data.results[after], page),
    ...(found >= 0 && { position: (page - 1) * pageSize + found + 1, count: data.count }),
  };
}

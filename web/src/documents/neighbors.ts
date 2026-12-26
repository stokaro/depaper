import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { documentsQuery, listPartQuery } from '../api/queries.ts';
import { usePreference } from '../start/app.tsx';
import { useFreshList } from './fresh-list.ts';
import { filtersFrom, orderFrom, orderingOf, pageFrom, searchText, withPage } from './list-address.ts';
import { beside, follow, isNearEdge, type Origin, pageAround, withOpen } from './walk.ts';

/** A document next to this one, and the query of the list page that has it. */
export interface Neighbor {
  id: number;
  list: string;
}

export interface Neighbors {
  previous?: Neighbor | undefined;
  next?: Neighbor | undefined;
  /** The list is not here yet, so the documents before and behind this one can still turn up. */
  isLoading?: boolean;
  /** The place in the list, from 1. It is missing when the document is no longer at its place. */
  position?: number | undefined;
  count?: number | undefined;
  /** The query of the page that has this document now. */
  list?: string | undefined;
}

/**
 * Finds the documents before and behind this one in the list that the user came from. The list changes while
 * the user works: a save takes a document out of it, and new ones arrive. So this remembers the order of the
 * documents, not only the place of one. It belongs into a part of the page that stays when another document
 * opens.
 */
export function useNeighbors(id: number, list: string | undefined, origin?: Origin): Neighbors {
  const pageSize = usePreference('documentListSize');
  const queries = useQueryClient();
  const address = useMemo(() => new URLSearchParams(list), [list]);
  const question = useMemo(() => {
    const order = orderFrom(address);
    const filters = filtersFrom(address);
    return { filters, ordering: orderingOf(filters, order) };
  }, [address]);
  const isOn = list !== undefined;

  // The part of the list around this page, or around another one when the document has moved to its edge.
  const page = pageFrom(address);
  const [center, setCenter] = useState({ id, list, page });
  const isHere = center.id === id && center.list === list;
  if (!isHere) setCenter({ id, list, page });
  const around = pageAround(isHere ? center.page : page, pageSize);
  const answer = useQuery({
    ...listPartQuery({ ...question, ...around }),
    staleTime: 5000,
    enabled: isOn,
    // The page that the user comes from has most neighbors already.
    placeholderData: () => {
      const known = queries.getQueryData(documentsQuery({ ...question, page, pageSize }).queryKey);
      return known && { start: (page - 1) * pageSize, count: known.count, results: known.results };
    },
  });
  const { data, isPlaceholderData, isError } = answer;
  useFreshList(question.filters, isPlaceholderData ? undefined : data);
  const part = useMemo(() => data && { ...data, ids: data.results.map((document) => document.id) }, [data]);

  const key = JSON.stringify(question);
  const [walk, setWalk] = useState<{ id: number; key: string; order: readonly number[] }>();
  const before = walk?.key === key ? walk.order : [];
  const isNew = walk?.key !== key || walk.id !== id;
  const known = isNew && part?.ids.includes(id) ? part.ids : follow(before, id, part);
  const order = known.length > 0 ? withOpen(known, id, origin) : withOpen(part?.ids ?? known, id, origin);
  if (isOn && (isNew || order !== walk.order)) setWalk({ id, key, order });

  if (!isOn) return {};
  const real = isPlaceholderData ? undefined : part;
  const found = beside(order, id, real);
  const pageOf = (other: number) => {
    const place = part?.ids.indexOf(other) ?? -1;
    return part && place >= 0 ? Math.floor((part.start + place) / pageSize) + 1 : page;
  };
  const neighbor = (other: number | undefined): Neighbor | undefined =>
    other === undefined ? undefined : { id: other, list: searchText(withPage(address, pageOf(other))) };

  const shown = [id, found.next, found.previous].find((one) => one !== undefined && real?.ids.includes(one));
  const needsMore = !!real && shown !== undefined && isNearEdge(real, real.ids.indexOf(shown));
  if (needsMore && isHere && pageOf(shown) !== center.page) setCenter({ id, list, page: pageOf(shown) });

  const isInPlace = part && order === part.ids && part.ids.includes(id);
  return {
    previous: neighbor(found.previous),
    next: neighbor(found.next),
    isLoading: !real && !isError,
    ...(isInPlace && {
      position: part.start + part.ids.indexOf(id) + 1,
      count: part.count,
      list: pageOf(id) === page ? list : searchText(withPage(address, pageOf(id))),
    }),
  };
}

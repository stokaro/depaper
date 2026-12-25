import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useRowSelection } from '../parts/row-selection.ts';
import { allLabelsQuery, type LabelKind } from './kinds.ts';
import { type LabelRow, rowsOf } from './rows.ts';

/**
 * The chosen entries. These are rows on the screen, or after "Select all" also the ones of the other pages. The
 * page knows every chosen entry with its rights, and an action reaches exactly these. `filter` is the text that
 * the names contain. With another one the choice ends, because its entries can be missing in the new list.
 *
 * The entries of all pages load again together with the list. So an entry that is gone is not chosen anymore, and
 * a question has the present names. An entry that has come since then is not chosen.
 */
export function useLabelSelection(kind: LabelKind, shown: readonly LabelRow[], filter: string) {
  const queries = useQueryClient();
  const [isAll, setAll] = useState(false);
  const { data: labels } = useQuery({ ...allLabelsQuery(kind, filter), enabled: isAll });
  const known = useMemo(() => {
    if (!isAll || !labels) return shown;
    // What stands on the screen counts, because the user decides by that.
    const seen = new Map(shown.map((row) => [row.id, row]));
    return rowsOf(labels).map((row) => seen.get(row.id) ?? row);
  }, [isAll, labels, shown]);
  const { ids, keys, onKeys, clear } = useRowSelection(known.map(({ id }) => id));
  const [before, setBefore] = useState(filter);
  // Also the back button changes the filter.
  if (before !== filter) {
    setBefore(filter);
    setAll(false);
    clear();
  }
  const present = useRef(filter);
  useLayoutEffect(() => {
    present.current = filter;
  });
  // The next choice begins with the rows on the screen again.
  if (isAll && !ids.length) setAll(false);
  const chosen = new Set(ids);
  return {
    rows: known.filter(({ id }) => chosen.has(id)),
    table: { ids, keys, onKeys, clear },
    clear,
    /** Chooses the entries of all pages, unless the user is somewhere else when the answer comes. */
    selectAll: async (isHere: () => boolean) => {
      const all = rowsOf(await queries.fetchQuery({ ...allLabelsQuery(kind, filter), staleTime: 0 }));
      if (!all.length || !isHere() || filter !== present.current) return;
      setAll(true);
      onKeys(new Set(all.map(({ id }) => id)));
    },
  };
}

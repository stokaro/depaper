import { useEffect, useLayoutEffect, useState, useSyncExternalStore } from 'react';
import type { Selection } from 'react-aria-components';
import type { Document } from '../../api/client.ts';
import { canPass } from '../../api/failure.ts';
import { matchingIds } from '../../api/queries.ts';
import { setFailing, subscribeToBack } from '../../api/server-state.ts';
import type { Filters } from '../list-address.ts';
import { type Chosen, countOf, everything, isChosen, nothing, SelectionStore } from './selection.ts';

const store = new SelectionStore(matchingIds);

/** What the list shows. While the next answer is on its way, these are the documents of the one before. */
interface Shown {
  documents: Document[];
  count: number;
  /** What the list has asked for, with its page and its order. It is missing until the answer is here. */
  question: string | undefined;
  time: number;
}

export interface DocumentSelection {
  chosen: Chosen;
  count: number;
  /** An action on the selection has to wait for this. */
  isReady: boolean;
  /** The selection could not be compared with the filter. */
  error: unknown;
  retry: () => void;
  /** The chosen documents of the page, for a table or a list of cards. */
  keys: Selection;
  onKeys: (keys: Selection) => void;
  selectPage: () => void;
  selectAll: () => void;
  /** Exactly these documents, and none that comes into the list later. */
  choose: (ids: readonly number[]) => void;
  clear: () => void;
}

/** Whether something is chosen. The list needs this before it has its documents. */
export const useHasChoice = (): boolean =>
  useSyncExternalStore(store.subscribe, () => {
    const { isAll, ids } = store.current().chosen;
    return isAll || ids.size > 0;
  });

/** The documents that the user has chosen in the list. They stay while the user is somewhere else. */
export function useSelection(filters: Filters, shown: Shown | undefined): DocumentSelection {
  const { chosen, state, error } = useSyncExternalStore(store.subscribe, store.current);
  const { documents = [], count: total = 0, question, time } = shown ?? {};
  // Before the browser draws, so that nobody sees the old choice as a ready one for the new filter.
  // biome-ignore lint/correctness/useExhaustiveDependencies: the question has the filters in it
  useLayoutEffect(() => {
    if (question !== undefined && time !== undefined) store.follow(filters, question, time, total);
  }, [question, time]);

  // This is no query, so it has to tell itself that it needs an answer. The list has a message about it.
  useEffect(() => {
    if (!canPass(error)) return;
    setFailing(store, 'quiet');
    // When everything loads again, the comparison follows the new answer of the list.
    const stop = subscribeToBack((isAll) => {
      if (!isAll) void store.compare();
    });
    return () => {
      stop();
      setFailing(store);
    };
  }, [error]);

  const onPage = documents.filter(({ id }) => isChosen(chosen, id));
  // The set of React Aria knows where the last range has begun. So it gets its own one back. An empty one could
  // come from another page, and a range from there cannot reach this page.
  const [last, setLast] = useState<ReadonlySet<string | number>>(new Set());
  const isLast = onPage.length > 0 && last.size === onPage.length && onPage.every(({ id }) => last.has(id));
  const onKeys = (keys: Selection) => {
    if (keys !== 'all') setLast(keys);
    const wanted = documents.map(({ id }) => [id, keys === 'all' || keys.has(id)] as const);
    store.change(new Map(wanted.filter(([id, isWanted]) => isWanted !== isChosen(chosen, id))));
  };
  return {
    chosen,
    count: countOf(chosen, total),
    isReady: state === 'ready' && question !== undefined,
    error,
    retry: () => void store.compare(),
    keys: isLast ? (last as Set<number>) : new Set(onPage.map(({ id }) => id)),
    onKeys,
    selectPage: () => onKeys('all'),
    selectAll: () => store.replace(everything, filters),
    choose: (ids) => store.replace({ isAll: false, ids: new Set(ids) }),
    clear: () => store.replace(nothing, filters),
  };
}

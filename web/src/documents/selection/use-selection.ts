import { useEffect, useState, useSyncExternalStore } from 'react';
import type { Selection } from 'react-aria-components';
import type { Document } from '../../api/client.ts';
import { matchingIds } from '../../api/queries.ts';
import type { Filters } from '../list-address.ts';
import { type Chosen, countOf, everything, isChosen, nothing, SelectionStore } from './selection.ts';

const store = new SelectionStore(matchingIds);

/** The answer that the list shows. While the next one is on its way, there is none. */
interface Answer {
  documents: Document[];
  count: number;
  /** What the list has asked for, with its page and its order. */
  question: string;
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
  clear: () => void;
}

/** The documents that the user has chosen in the list. They stay while the user is somewhere else. */
export function useSelection(filters: Filters, answer: Answer | undefined): DocumentSelection {
  const { chosen, state, error } = useSyncExternalStore(store.subscribe, store.current);
  const { documents = [], count: total = 0, question, time } = answer ?? {};
  // biome-ignore lint/correctness/useExhaustiveDependencies: the question has the filters in it
  useEffect(() => {
    if (question !== undefined && time !== undefined) store.follow(filters, question, time);
  }, [question, time]);

  const onPage = documents.filter(({ id }) => isChosen(chosen, id));
  // The set of React Aria knows where the last range has begun. So it gets its own one back.
  const [last, setLast] = useState<ReadonlySet<string | number>>(new Set());
  const isLast = last.size === onPage.length && onPage.every(({ id }) => last.has(id));
  const onKeys = (keys: Selection) => {
    if (keys !== 'all') setLast(keys);
    const wanted = documents.map(({ id }) => [id, keys === 'all' || keys.has(id)] as const);
    store.change(new Map(wanted.filter(([id, isWanted]) => isWanted !== isChosen(chosen, id))));
  };
  return {
    chosen,
    count: countOf(chosen, total),
    isReady: state === 'ready' && !!answer,
    error,
    retry: () => void store.compare(),
    keys: isLast ? (last as Set<number>) : new Set(onPage.map(({ id }) => id)),
    onKeys,
    selectPage: () => onKeys('all'),
    selectAll: () => store.replace(everything, filters),
    clear: () => store.replace(nothing, filters),
  };
}

import { useCallback, useState } from 'react';
import type { Key, Selection } from 'react-aria-components';

export interface RowSelection {
  /** The chosen rows, in the order of the list. */
  ids: number[];
  /** For the table. */
  keys: Selection;
  onKeys: (keys: Selection) => void;
  /** For a list that is no table. The function stays the same. */
  choose: (id: number, isChosen: boolean) => void;
  clear: () => void;
}

/**
 * The chosen rows of a list with pages. Only rows that are on the screen can be chosen. So an action never
 * reaches something that the user does not see. A row that goes away leaves the selection, for example with
 * another page, or when somebody else has removed it.
 *
 * The document list has a selection for all of its pages, see `src/documents/selection/`.
 */
export function useRowSelection(shown: readonly number[]): RowSelection {
  const [keys, setKeys] = useState<ReadonlySet<Key>>(new Set());
  const ids = shown.filter((id) => keys.has(id));
  // Otherwise a row that comes back would be chosen again. The set of React Aria stays as long as it is right,
  // because it also knows where a range with Shift begins.
  if (ids.length !== keys.size) setKeys(new Set(ids));
  return {
    ids,
    keys: keys as Set<Key>,
    onKeys: (next) => setKeys(next === 'all' ? new Set(shown) : next),
    choose: useCallback(
      (id, isChosen) =>
        setKeys((before) => new Set(isChosen ? [...before, id] : [...before].filter((one) => one !== id))),
      [],
    ),
    clear: () => setKeys(new Set()),
  };
}

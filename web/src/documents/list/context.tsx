import { createContext, useContext } from 'react';
import type { FieldId } from '../display.ts';
import type { OneOfField } from '../filters/choices.ts';
import type { Filters } from '../list-address.ts';
import type { Names } from '../names.ts';

/** What every row and card needs, besides its document. */
export interface ListContextValue {
  names: Names;
  visible: FieldId[];
  filters: Filters;
  /** The query of this list. A document keeps it, so that it finds its way back and its neighbors. */
  list: string;
  /** The words of the search, for the preview. */
  words: string[];
  /** Filters the list by one object, or takes this filter away. */
  onFilter: (kind: OneOfField | 'tag', id: number) => void;
}

export const ListContext = createContext<ListContextValue | undefined>(undefined);

export function useList(): ListContextValue {
  const list = useContext(ListContext);
  if (!list) throw new Error('This part belongs into the document list');
  return list;
}

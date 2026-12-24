import { createContext, useContext } from 'react';
import type { CustomField } from '../../api/client.ts';
import type { FieldId } from '../display.ts';
import type { OneOfField } from '../filters/choices.ts';
import type { Filters } from '../list-address.ts';
import type { Names } from '../names.ts';
import type { Titles } from './custom.tsx';

/** What every row and card needs, besides its document. */
export interface ListContextValue {
  names: Names;
  visible: FieldId[];
  /** The custom fields that the user has switched on. */
  columns: readonly CustomField[];
  /** The titles of the documents that such a field links to. */
  titles: Titles;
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

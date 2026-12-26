/**
 * The way back to a list of documents. This is apart from the state of a view, because the plain list and the page of
 * a document need nothing else.
 */

import { searchText } from '../documents/list-address.ts';

/** The address of a list, for a link. `list` is a search of the plain list or comes from `listOf()`. */
export function addressOfList(list: string): string {
  const address = new URLSearchParams(list);
  const view = address.get('view');
  if (view === null) return `/documents${list}`;
  address.delete('view');
  if (address.has('changed')) return `/view/${view}${searchText(address)}`;
  const page = address.get('page');
  return `/view/${view}${page ? `?page=${page}` : ''}`;
}

/** The view of such a list, if the user has changed it and not saved it. */
export function changedViewIn(list: string | undefined): number | undefined {
  const address = new URLSearchParams(list);
  return address.has('view') && address.has('changed') ? Number(address.get('view')) : undefined;
}

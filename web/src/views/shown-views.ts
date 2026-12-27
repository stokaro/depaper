import { useQuery } from '@tanstack/react-query';
import { viewsQuery } from '../api/start-queries.ts';
import { may } from '../pages/table.ts';
import type { PreferenceChanges } from '../preferences/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import type { View } from './state.ts';

/** Where a user can have a view at hand. It belongs to the user, and not to the view. */
export type Shelf = 'sidebar' | 'dashboard';

/** The views that the user has put there, in the order of the user. The others follow by name. */
export function useShownViews(shelf: Shelf): View[] {
  const myself = useMyself();
  const visible = usePreference(`saved_views.${shelf}_views_visible_ids`);
  const order = usePreference(`saved_views.${shelf}_views_sort_order`);
  const isWanted = visible.length > 0 && may(myself, 'view_savedview') && may(myself, 'view_document');
  const { data } = useQuery({ ...viewsQuery, enabled: isWanted });
  if (!isWanted || !data) return [];
  const placeOf = ({ id }: View) => {
    const place = order.indexOf(id);
    return place < 0 ? order.length : place;
  };
  // The server sends them sorted by name. A deleted view can still be in the list of the user.
  return [...data.values()]
    .filter(({ id }) => visible.includes(id))
    .sort((one, other) => placeOf(one) - placeOf(other));
}

/** Puts a view on a shelf. The IDs of views that are gone leave it at the same time. */
export const withShown = (
  shelves: readonly { shelf: Shelf; visible: readonly number[] }[],
  id: number,
  known: ReadonlyMap<number, unknown>,
): PreferenceChanges =>
  Object.fromEntries(
    shelves.map(({ shelf, visible }) => [
      `saved_views.${shelf}_views_visible_ids`,
      [...visible.filter((one) => one !== id && known.has(one)), id],
    ]),
  );

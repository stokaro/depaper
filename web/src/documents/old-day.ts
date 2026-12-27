import { type QueryKey, useQueryClient } from '@tanstack/react-query';
import { hasPeriod } from './filters/dates.ts';
import type { Filters } from './list-address.ts';
import { dayIn, useServerDay, useServerZone } from './server-day.ts';

/**
 * The day that a list with a period is still about, if the server has another one now. "Today" means other documents
 * after midnight, and nothing tells the page about it.
 */
export function useOldDay(filters: Filters, list: QueryKey): string | undefined {
  const zone = useServerZone();
  const today = useServerDay();
  const loadedAt = useQueryClient().getQueryState(list)?.dataUpdatedAt;
  if (!loadedAt || !hasPeriod(filters)) return undefined;
  const day = dayIn(zone, loadedAt);
  return day === today ? undefined : day;
}

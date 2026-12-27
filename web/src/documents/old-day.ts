import { hasPeriod } from './filters/dates.ts';
import type { Filters } from './list-address.ts';
import { dayIn, useServerDay, useServerZone } from './server-day.ts';

/**
 * Tells for the time when a list was loaded which day it is still about, if the server has another one now. "Today"
 * means other documents after midnight, and nothing tells the page about it. The page draws again soon after
 * midnight. A question before that can ask this function too, because it looks at the clock itself.
 */
export function useOldDay(filters: Filters): (loadedAt: number | undefined) => string | undefined {
  const zone = useServerZone();
  useServerDay();
  return (loadedAt) => {
    if (!loadedAt || !hasPeriod(filters)) return undefined;
    const day = dayIn(zone, loadedAt);
    return day === dayIn(zone) ? undefined : day;
  };
}

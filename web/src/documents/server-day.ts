import { type QueryKey, useQueryClient } from '@tanstack/react-query';
import { useSyncExternalStore } from 'react';
import { useMyself } from '../start/app.tsx';
import { hasPeriod } from './filters/dates.ts';
import type { Filters } from './list-address.ts';

/** Milliseconds between two looks at the clock. A computer that sleeps over midnight misses every longer timer. */
const pause = 15_000;

/** The day in this time zone, as `YYYY-MM-DD`. */
export function dayIn(zone: string | undefined, time = Date.now()): string {
  const format = (timeZone: string | undefined) =>
    new Intl.DateTimeFormat('en-US', {
      calendar: 'gregory',
      numberingSystem: 'latn',
      ...(timeZone && { timeZone }),
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
    }).formatToParts(time);
  let parts: Intl.DateTimeFormatPart[];
  try {
    parts = format(zone);
  } catch {
    // An old browser does not know every zone. Its own one is the best that is left.
    parts = format(undefined);
  }
  const part = (type: string) => parts.find((one) => one.type === type)?.value ?? '';
  return `${part('year').padStart(4, '0')}-${part('month')}-${part('day')}`;
}

function subscribe(listener: () => void): () => void {
  const timer = setInterval(listener, pause);
  document.addEventListener('visibilitychange', listener);
  return () => {
    clearInterval(timer);
    document.removeEventListener('visibilitychange', listener);
  };
}

/** The time zone in which the server counts days. An older server does not tell it. */
export function useServerZone(): string | undefined {
  const { time_zone: zone } = useMyself().settings;
  return typeof zone === 'string' && zone ? zone : undefined;
}

/** The present day where the user is. */
export const useBrowserDay = (): string => useSyncExternalStore(subscribe, () => dayIn(undefined));

/** The present day of the server. It changes at midnight there, also while the page stays open. */
export function useServerDay(): string {
  const zone = useServerZone();
  return useSyncExternalStore(subscribe, () => dayIn(zone));
}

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

import type { Myself } from '../api/client.ts';

const day = 24 * 60 * 60 * 1000;

/**
 * The days until the server may remove what was deleted at this time: the setting of the server without the full
 * days that have passed. So 1 means that less than a day is left, and 0 that it goes with the next clean-up. All
 * times are milliseconds since 1970.
 */
export function daysLeft(deletedAt: number, delay: number, now: number): number {
  // The clock of this computer can be behind the one of the server.
  const passed = Math.max(Math.floor((now - deletedAt) / day), 0);
  return Math.max(delay - passed, 0);
}

/** For how many days the trash keeps a document. Undefined if the server never empties it by itself. */
export function daysInTrash({ trash_delay, trash_cleanup_enabled }: Myself['settings']): number | undefined {
  return trash_cleanup_enabled === true && typeof trash_delay === 'number' ? trash_delay : undefined;
}

const day = 24 * 60 * 60 * 1000;

/**
 * The full days until the server may remove what was deleted at this time. `delay` is the setting of the
 * server. 0 means that it goes with the next clean-up. All times are milliseconds since 1970.
 */
export function daysLeft(deletedAt: number, delay: number, now: number): number {
  // The clock of this computer can be behind the one of the server.
  const passed = Math.max(Math.floor((now - deletedAt) / day), 0);
  return Math.max(delay - passed, 0);
}

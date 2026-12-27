import type { QueryClient } from '@tanstack/react-query';

/** Milliseconds. The messages about one change come together. */
const pauseOfMessages = 200;
/** Milliseconds from the end of a list to its next load. Another user can import a thousand files. */
const pauseOfLists = 5000;

/**
 * The pause after something that is less important than the rest, so that it takes at most a tenth of the time of the
 * server. `took` is how long it has needed. Both are milliseconds.
 */
export const seldom = (took: number): number => Math.max(pauseOfLists, 10 * took);

/**
 * Loads what begins with this key, once for all messages that come together. A list can be large, and the server
 * can need longer for it than the pause. So a running request comes to its end, and the pause begins there. `wait` can
 * name a longer one, in milliseconds from now, and `restAfter` one that depends on how long the last load has needed.
 */
export function loader(
  queries: QueryClient,
  key: string,
  wait = () => 0,
  restAfter: (took: number) => number = () => pauseOfLists,
) {
  const queryKey = [key];
  let running = 0;
  /** The time before which nothing is asked again. */
  let quietUntil = Number.NEGATIVE_INFINITY;
  /** Something has changed since the running request began. */
  let isOld = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const load = async (cancelRefetch: boolean) => {
    clearTimeout(timer);
    timer = undefined;
    // A request of the page can be older than the message. The query takes its answer, and then loads once more.
    isOld = queries
      .getQueryCache()
      .findAll({ queryKey, type: 'active', fetchStatus: 'fetching' })
      .some(({ state }) => !cancelRefetch || state.data === undefined);
    running += 1;
    const began = Date.now();
    await queries.invalidateQueries({ queryKey }, { cancelRefetch });
    running -= 1;
    quietUntil = Date.now() + restAfter(Date.now() - began);
    if (isOld && !running) soon();
  };
  const soon = () => {
    if (running) isOld = true;
    else timer ??= setTimeout(load, Math.max(pauseOfMessages, quietUntil - Date.now(), wait()), false);
  };
  return {
    /** The user waits for the new values, so an older request ends at once. */
    now: () => void load(true),
    soon,
  };
}

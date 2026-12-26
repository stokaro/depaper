import type { QueryClient } from '@tanstack/react-query';

/** Milliseconds. The messages about one change come together. */
const pauseOfMessages = 200;
/** Milliseconds from the end of a list to its next load. Another user can import a thousand files. */
const pauseOfLists = 5000;

/**
 * Loads what begins with this key, once for all messages that come together. A list can be large, and the server
 * can need longer for it than the pause. So a running request comes to its end, and the pause begins there.
 */
export function loader(queries: QueryClient, key: string) {
  const queryKey = [key];
  let running = 0;
  let ended = Number.NEGATIVE_INFINITY;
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
    await queries.invalidateQueries({ queryKey }, { cancelRefetch });
    running -= 1;
    ended = Date.now();
    if (isOld && !running) soon();
  };
  const soon = () => {
    if (running) isOld = true;
    else timer ??= setTimeout(load, Math.max(pauseOfMessages, ended + pauseOfLists - Date.now()), false);
  };
  return {
    /** The user waits for the new values, so an older request ends at once. */
    now: () => void load(true),
    soon,
  };
}

import { pageAddress } from '../address.ts';
import type { FailureKind } from './failure.ts';

/**
 * Whether the interface can work with the server at this moment. Each answer
 * passes here, so a page does not have to look for an ended session or for a
 * server that is away.
 */
export type ServerState = 'ready' | 'away' | 'signed-out';

/**
 * For a question that is asked again and again. Without an end, one request that
 * never gets an answer would stop all others, for example after a computer has
 * changed its network.
 */
export const answerLimit = (): AbortSignal => AbortSignal.timeout(20_000);

/** Seconds between two questions whether the server is back. */
const pauses = [1, 2, 4, 8, 15];

let state: ServerState = 'ready';
let hasRefusedChange = false;
let timer: ReturnType<typeof setTimeout> | undefined;
/** The newest question whether the server is back. The answers to older ones do not count. */
let question = 0;
const listeners = new Set<(state: ServerState) => void>();

export const serverState = (): ServerState => state;

/** Whether the server has refused a change since the session ended. Files are sent again by themselves. */
export const hasLostChange = (): boolean => hasRefusedChange;

export function subscribeToServer(listener: (state: ServerState) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function change(next: ServerState): void {
  if (state === next) return;
  state = next;
  clearTimeout(timer);
  for (const listener of listeners) listener(next);
  if (next === 'away') ask(0);
}

/** Every request reports how it ended. An end without a failure has no kind. */
export function report(kind?: FailureKind, isChange = false): void {
  if (kind === 'signed-out') {
    // Several requests can end with the session, and the change is not always the first one.
    const isNews = isChange && state === 'signed-out' && !hasRefusedChange;
    hasRefusedChange = isChange || (state === 'signed-out' && hasRefusedChange);
    if (isNews) for (const listener of listeners) listener(state);
    change('signed-out');
    return;
  }
  // Without a session, an answer to another request does not make the page usable again.
  if (state === 'signed-out') return;
  if (kind === 'away') change('away');
  // This answer can be older than the failure, and the connection is still broken. A new question tells.
  else if (state === 'away') askNow();
}

/** The user has signed in again. */
export function signedIn(): void {
  if (state === 'signed-out') change('ready');
}

function ask(attempt: number, pause = pauses[Math.min(attempt, pauses.length - 1)] ?? 15): void {
  clearTimeout(timer);
  question += 1;
  const own = question;
  timer = setTimeout(async () => {
    const isBack = await fetch(pageAddress('healthz'), { signal: answerLimit() }).then(
      ({ ok }) => ok,
      () => false,
    );
    if (state !== 'away' || own !== question) return;
    if (isBack) change('ready');
    else ask(attempt + 1);
  }, pause * 1000);
}

/** Asks at once, for a user who does not want to wait. */
export function askNow(): void {
  if (state === 'away') ask(0, 0);
}

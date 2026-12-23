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
let timer: ReturnType<typeof setTimeout> | undefined;
const listeners = new Set<(state: ServerState) => void>();

export const serverState = (): ServerState => state;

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
export function report(kind?: FailureKind): void {
  if (kind === 'signed-out') change('signed-out');
  // Without a session, an answer to another request does not make the page usable again.
  else if (state !== 'signed-out') change(kind === 'away' ? 'away' : 'ready');
}

/** The user has signed in again. */
export function signedIn(): void {
  if (state === 'signed-out') change('ready');
}

function ask(attempt: number, pause = pauses[Math.min(attempt, pauses.length - 1)] ?? 15): void {
  timer = setTimeout(async () => {
    const isBack = await fetch(pageAddress('healthz'), { signal: answerLimit() }).then(
      ({ ok }) => ok,
      () => false,
    );
    if (state !== 'away') return;
    if (isBack) change('ready');
    else ask(attempt + 1);
  }, pause * 1000);
}

/** Asks at once, for a user who does not want to wait. */
export function askNow(): void {
  if (state !== 'away') return;
  clearTimeout(timer);
  ask(0, 0);
}

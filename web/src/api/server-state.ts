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

/** Seconds until something that has failed is asked for again. */
const pauses = [1, 2, 4, 8, 15, 25];
/** Seconds. The question whether the server is back is cheap, and the user waits for nothing else. */
const longestAway = 5;
/** Milliseconds. A server that does not answer such a small question is away, also if it only hangs. */
const longestAnswer = 5000;
/** Milliseconds. After so much time without a failure, the pauses begin with the first one again. */
const calm = 60_000;
/** Seconds. A time in `Retry-After` counts up to here, because one address must not hold all the others for longer. */
const longestWait = 300;
/**
 * Milliseconds. A failure so shortly before the end of a pause begins the next one. A query repeats itself after the
 * same time, so this is common. Whoever has just failed does not know it yet, and would miss the end of the pause.
 */
const margin = 500;

let state: ServerState = 'ready';
let hasRefusedChange = false;
/** The number of pauses since the last calm time. */
let attempt = 0;
let lastFailure = Number.NEGATIVE_INFINITY;
let timer: ReturnType<typeof setTimeout> | undefined;
/** The end of the running pause. */
let end = 0;
/** A change got no answer. If the server has made it, everything on the page can be old. */
let hasOpenChange = false;
/** An answer has named this time. Before it, only the user can ask again. */
let earliest = 0;
/** The newest question whether the server is there. The answers to older ones do not count. */
let question = 0;
let isChecking = false;
/** What an open page can miss although the server is there. */
export type Part = 'page' | 'imports';
/** Whoever needs an answer, has failed and asks again. A request that nobody repeats is not here. */
const failing = new Map<unknown, Part>();
const listeners = new Set<(state: ServerState) => void>();
const waiting = new Set<(isAll: boolean) => void>();
const watching = new Set<() => void>();

export const serverState = (): ServerState => state;

/** Whether the server has refused a change since the session ended. Files are sent again by themselves. */
export const hasLostChange = (): boolean => hasRefusedChange;

/** The part that does not load although the server is there. The page says more than the imports alone. */
export function failingPart(): Part | undefined {
  const parts = [...failing.values()];
  return parts.includes('page') ? 'page' : parts[0];
}

/**
 * Says that `who` needs an answer and does not get one. Without a part, this is over: the answer is there, or
 * nobody needs it any more.
 */
export function setFailing(who: unknown, part?: Part): void {
  changeFailing(() => {
    // While the whole server is away, everything fails. Later all of it loads again, and shows what still fails.
    if (part && state === 'ready') failing.set(who, part);
    else failing.delete(who);
  });
}

export function subscribeToFailingPart(listener: () => void): () => void {
  watching.add(listener);
  return () => watching.delete(listener);
}

export function subscribeToServer(listener: (state: ServerState) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * Tells when a request without an answer can be sent again. With `isAll`, everything on the page can be old: the
 * server was away, the session was over, or nobody knows whether the server has made a change. Without it, only a
 * part has failed, and the rest needs nothing.
 */
export function subscribeToBack(listener: (isAll: boolean) => void): () => void {
  waiting.add(listener);
  return () => waiting.delete(listener);
}

/** Whether nothing has failed just now. Otherwise `subscribeToBack` tells when to go on. */
export const isCalm = (): boolean => state === 'ready' && !isChecking && timer === undefined;

/** The first two pauses are so short that a question can wait for them before it says that it has failed. */
export const isShortFailure = (): boolean => attempt <= 2;

function tellState(): void {
  for (const listener of [...listeners]) listener(state);
}

const tellBack = (isAll: boolean): void => {
  for (const listener of [...waiting]) listener(isAll);
};

function changeFailing(change: () => void): void {
  const before = failingPart();
  change();
  if (failingPart() === before) return;
  for (const listener of [...watching]) listener();
}

function stopTimer(): void {
  clearTimeout(timer);
  timer = undefined;
  isChecking = false;
  question += 1;
}

function change(next: ServerState): void {
  if (state === next) return;
  state = next;
  stopTimer();
  changeFailing(() => failing.clear());
  hasOpenChange = false;
  tellState();
  if (next === 'ready') tellBack(true);
}

/** Every request reports how it ended. An end without a failure has no kind. `wait` is the time in `Retry-After`. */
export function report(kind?: FailureKind, isChange = false, wait = 0): void {
  if (kind === 'signed-out') {
    // Several requests can end with the session, and the change is not always the first one.
    const isNews = isChange && state === 'signed-out' && !hasRefusedChange;
    hasRefusedChange = isChange || (state === 'signed-out' && hasRefusedChange);
    if (isNews) tellState();
    change('signed-out');
    return;
  }
  // Without a session, an answer to another request does not make the page usable again.
  if (state === 'signed-out' || kind !== 'away') return;
  hasOpenChange ||= isChange;
  earliest = Math.max(earliest, Date.now() + 1000 * Math.min(wait, longestWait));
  const pause = nextPause();
  if (pause !== undefined) void check(pause);
  // The pause has begun with a failure that did not name so long a time.
  else if (state === 'ready' && timer !== undefined && end < earliest) startPause(0);
}

/** All failures that come together have one pause. */
function nextPause(): number | undefined {
  const now = Date.now();
  if (now - lastFailure > calm) attempt = 0;
  lastFailure = now;
  if (state === 'ready' && timer !== undefined && end - now < margin) stopTimer();
  if (!isCalm()) return undefined;
  attempt += 1;
  return pauses[Math.min(attempt, pauses.length) - 1];
}

/** The user has signed in again. */
export function signedIn(): void {
  if (state === 'signed-out') change('ready');
}

/** Whether the server answers the smallest question. A newer question makes the result undefined. */
async function isThere(limit: AbortSignal): Promise<boolean | undefined> {
  question += 1;
  const own = question;
  const answer = await fetch(pageAddress('healthz'), { signal: limit }).then(
    ({ ok }) => ok,
    () => false,
  );
  return own === question ? answer : undefined;
}

/** One address can fail while the others work, for example behind a proxy that limits the requests. */
async function check(pause: number): Promise<void> {
  isChecking = true;
  const answer = await isThere(AbortSignal.timeout(longestAnswer));
  if (answer === undefined) return;
  isChecking = false;
  if (answer) return startPause(pause);
  change('away');
  waitForServer(0, pause);
}

/** The next question comes after so many seconds, but not before the time that an answer has named. */
function startPause(pause: number): void {
  clearTimeout(timer);
  end = Math.max(Date.now() + 1000 * pause, earliest);
  timer = setTimeout(askFailed, end - Date.now());
}

/** Whoever has failed asks again now. */
function askFailed(): void {
  const isAll = hasOpenChange;
  hasOpenChange = false;
  stopTimer();
  tellBack(isAll);
}

function waitForServer(attempts: number, pause: number): void {
  stopTimer();
  timer = setTimeout(async () => {
    const answer = await isThere(answerLimit());
    if (answer) change('ready');
    else if (answer === false)
      waitForServer(attempts + 1, Math.min(pauses[attempts + 1] ?? longestAway, longestAway));
  }, pause * 1000);
}

/** Asks at once, for a user who does not want to wait. */
export function askNow(): void {
  if (state === 'away') waitForServer(0, 0);
  else if (timer !== undefined) askFailed();
}

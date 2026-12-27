import { pageAddress } from '../address.ts';
import { type FailureKind, isOfGateway, isTemporary } from './failure.ts';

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
const pauses = [1, 2, 4, 8, 15];
const longestPause = 25;
/** Seconds. A time in `Retry-After` counts up to here, because all others wait too. */
const longestNamed = 60;
/** Seconds. The question whether the server is back is cheap, and the user waits for nothing else. */
const longestAway = 5;
/** Milliseconds. A server that does not answer such a small question is away, also if it only hangs. */
const longestAnswer = 5000;
/** Milliseconds. After so much time without a failure, the pauses begin with the first one again. */
const calm = 60_000;
/**
 * Milliseconds. The same if everything that had failed was asked again, and nothing of it fails for so long. Then the
 * next failure is a new one, for example another short break of a weak connection.
 */
const settled = 10_000;
/**
 * Milliseconds. Whoever has failed so shortly before the end of a pause does not know it yet, or would be asked
 * again at once. Another round follows for it. A query repeats itself after the same time, so this is common.
 */
const margin = 500;

let state: ServerState = 'ready';
let hasRefusedChange = false;
/** The number of pauses since the last calm time. */
let attempt = 0;
let lastFailure = Number.NEGATIVE_INFINITY;
/** When everything that had failed was asked again. */
let lastRound = Number.NEGATIVE_INFINITY;
/** No file has arrived since the last one that did not. A file is not in `failing`, because it can need minutes. */
let hasLostFile = false;
let timer: ReturnType<typeof setTimeout> | undefined;
let roundEnd: ReturnType<typeof setTimeout> | undefined;
/** The longest time in seconds that a failure has named since the last pause began. */
let named = 0;
/** A change got no answer. If the server has made it, everything on the page can be old. */
let hasOpenChange = false;
/** The newest question whether the server is there. The answers to older ones do not count. */
let question = 0;
let isChecking = false;
/** What an open page can miss although the server is there. */
export type Part = 'page' | 'imports';
/**
 * Whoever needs an answer, has failed and asks again. A request that nobody repeats is not here. What is `quiet`
 * has failed too seldom for a message.
 */
const failing = new Map<unknown, Part | 'quiet'>();
const listeners = new Set<(state: ServerState) => void>();
const waiting = new Set<(isAll: boolean) => void>();
const watching = new Set<() => void>();

export const serverState = (): ServerState => state;

/** Whether the server has refused a change since the session ended. Files are sent again by themselves. */
export const hasLostChange = (): boolean => hasRefusedChange;

/** The part that does not load although the server is there. The page says more than the imports alone. */
export function failingPart(): Part | undefined {
  const parts = [...failing.values()];
  return (['page', 'imports'] as const).find((part) => parts.includes(part));
}

/**
 * Says that `who` needs an answer and does not get one. Without a part, this is over: the answer is there, or
 * nobody needs it any more.
 */
export function setFailing(who: unknown, part?: Part | 'quiet'): void {
  changeFailing(() => {
    // While the whole server is away, everything fails. Later all of it loads again, and shows what still fails.
    if (part && state === 'ready') failing.set(who, part);
    else failing.delete(who);
  });
  // After an answer, the others of this round can still name a time.
  if (part) goOn();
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

/** Ends when a request that has failed can be sent again. */
export const whenBack = (): Promise<void> =>
  new Promise((done) => {
    if (isCalm()) return done();
    const stop = subscribeToBack(() => {
      stop();
      done();
    });
  });

/** Whether a failure at this time belongs to the next round. Somebody can set the clock of the computer back. */
export const isJustNow = (time: number): boolean => Math.abs(Date.now() - time) < margin;

/** The first two pauses are so short that a question can wait for them before it says that it has failed. */
export const isShortFailure = (): boolean => attempt <= 2;

function tellState(): void {
  for (const listener of [...listeners]) listener(state);
}

const tellBack = (isAll: boolean): void => {
  lastRound = Date.now();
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
  named = 0;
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
  if (state === 'signed-out' || !isTemporary(kind)) return;
  // The server has not made this change, and nobody repeats it.
  if (isChange && kind !== 'away') return;
  hasOpenChange ||= isChange;
  named = Math.max(named, wait);
  const now = Date.now();
  const isNew = !failing.size && !hasLostFile && lastFailure < lastRound && now - lastRound > settled;
  if (isNew || now - lastFailure > calm) attempt = 0;
  lastFailure = now;
  if (isCalm()) void beginPause();
}

/** A file did not reach the server. Nobody knows how many of the next ones have the same end. */
export function fileLost(): void {
  hasLostFile = true;
}

/**
 * A file has arrived. After a lost one, that is a proof that the connection works again in both directions, so the next
 * break is a new one. Without this, somebody with a weak connection would wait longer after each break, although the
 * server is there. All failures share the pauses, so one that has nothing to do with files begins again too.
 */
export function fileArrived(): void {
  if (hasLostFile) attempt = 0;
  hasLostFile = false;
}

/** The user has signed in again. */
export function signedIn(): void {
  if (state === 'signed-out') change('ready');
}

/**
 * Whether the server answers the smallest question. A newer question makes the result undefined. A proxy can refuse
 * this address and still let the others through, so only the answers of a gateway mean that nobody is there.
 */
async function isThere(limit: AbortSignal): Promise<boolean | undefined> {
  question += 1;
  const own = question;
  const answer = await fetch(pageAddress('healthz'), { signal: limit }).then(
    ({ status }) => !isOfGateway(status),
    () => false,
  );
  return own === question ? answer : undefined;
}

/**
 * One address can fail while the others work, for example behind a proxy that limits the requests. All failures
 * have one pause. It gets its length here, and nothing that fails meanwhile moves its end. Otherwise a question with
 * a timer of its own could keep all others waiting for ever.
 */
async function beginPause(): Promise<void> {
  attempt += 1;
  const own = pauses[attempt - 1] ?? longestPause;
  isChecking = true;
  const answer = await isThere(AbortSignal.timeout(longestAnswer));
  if (answer === undefined) return;
  isChecking = false;
  if (!answer) {
    change('away');
    return waitForServer(0, own);
  }
  timer = setTimeout(askFailed, 1000 * Math.max(own, Math.min(named, longestNamed)));
  named = 0;
}

/**
 * As long as something fails, a pause runs or a question is on its way. Who hears of a failure late, or leaves a
 * round out, is not forgotten this way.
 */
function goOn(): void {
  if (failing.size && isCalm()) void beginPause();
}

/** Whoever has failed asks again now. */
function askFailed(): void {
  const isAll = hasOpenChange;
  const isMissed = isJustNow(lastFailure);
  hasOpenChange = false;
  stopTimer();
  tellBack(isAll);
  if (isMissed && isCalm()) void beginPause();
  // The next pause does not begin at once, because the new answers can name a time for it.
  clearTimeout(roundEnd);
  roundEnd = setTimeout(goOn, longestAnswer);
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
  named = 0;
  if (state === 'away') waitForServer(0, 0);
  else if (state === 'ready') askFailed();
}

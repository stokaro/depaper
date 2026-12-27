import type { Filters } from '../documents/list-address.ts';
import { seldom } from '../start/loader.ts';

/**
 * How many documents each saved view has, for the navigation (#457). The numbers are less important than everything
 * else that the server does, so the rules here are about asking seldom.
 */

/** So many lists fit into one request. */
const mostAtOnce = 50;
/** Milliseconds. So long a list without a number leaves the server alone. */
export const restOfSlow = 5 * 60_000;
/** Milliseconds. A list that needs longer than this does not come back into the request with all others. */
const quick = 500;
/**
 * Milliseconds. The server ends a request after 5 seconds. If it needed about as long, a list without a number can
 * also be one that it did not reach.
 */
const nearlyAll = 4000;

/** The numbers in the order of the lists. Null means that the server did not count this one. */
export type Ask = (lists: readonly Filters[], signal: AbortSignal) => Promise<readonly (number | null)[]>;

interface Known {
  count: number | null;
  /**
   * When the question for this number began, of this class or of the page with its own list. A change can come while
   * the server counts, and nobody knows whether the number has it.
   */
  at: number;
  /** When the server has answered to this question. */
  askedAt: number;
  /** The time was not enough for it beside the others, so it is asked alone. */
  isSlow: boolean;
}

export const keyOfList = (list: Filters): string =>
  JSON.stringify(Object.entries(list).toSorted(([one], [other]) => (one < other ? -1 : 1)));

export class Numbers {
  private readonly known = new Map<string, Known>();
  private changedAt = Number.NEGATIVE_INFINITY;
  /** Until then, nothing is asked that can wait. */
  private quietUntil = Number.NEGATIVE_INFINITY;
  private readonly ask: Ask;
  private readonly now: () => number;

  constructor(ask: Ask, now: () => number = Date.now) {
    this.ask = ask;
    this.now = now;
  }

  /** A document has changed at this time, so each older number can be wrong. */
  changedSince(time: number): void {
    this.changedAt = Math.max(this.changedAt, time);
  }

  /** The page has asked for a list itself, at this time. The result says whether no newer number is known. */
  tell(list: Filters, count: number, at: number): boolean {
    const key = keyOfList(list);
    const known = this.known.get(key);
    if (known && known.count !== null && known.at > at) return false;
    const { askedAt = 0, isSlow = false } = known ?? {};
    this.known.set(key, { count, at, askedAt, isSlow });
    return true;
  }

  /**
   * Asks for all numbers, with one request as long as the server has the time for it. A list that got none waits for
   * five minutes, and then it is asked alone, so that it has the whole time. Only one of them comes in each round.
   */
  async round(lists: readonly Filters[], signal: AbortSignal): Promise<Record<string, number>> {
    const begin = this.now();
    // Two views can have the same documents.
    const different = [...new Map(lists.map((list) => [keyOfList(list), list])).values()];
    let open = different.filter((list) => !this.known.get(keyOfList(list))?.isSlow);
    while (open.length > 0) open = await this.askFor(open, signal);
    const due = this.now() >= this.quietUntil && different.find((list) => this.waits(list) <= 0);
    if (due) {
      const start = this.now();
      const [count = null] = await this.ask([due], signal);
      this.keep(due, count, start, count === null || this.now() - start > quick);
    }
    this.quietUntil = this.now() + seldom(this.now() - begin);
    return this.shown(lists);
  }

  /** One request. The result is what still has to be asked for. */
  private async askFor(open: readonly Filters[], signal: AbortSignal): Promise<Filters[]> {
    const part = open.slice(0, mostAtOnce);
    const start = this.now();
    const counts = await this.ask(part, signal);
    const missing: Filters[] = [];
    for (const [index, list] of part.entries()) {
      const { [index]: count = null } = counts;
      if (count === null) missing.push(list);
      else this.keep(list, count, start, false);
    }
    const others = open.slice(mostAtOnce);
    // Each further request has fewer lists, so this comes to an end.
    if (missing.length < part.length && this.now() - start >= nearlyAll) return [...missing, ...others];
    for (const list of missing) this.keep(list, null, start, true);
    return others;
  }

  private keep(list: Filters, count: number | null, start: number, isSlow: boolean): void {
    const key = keyOfList(list);
    const before = this.known.get(key);
    // The page itself has counted it, and nothing has changed since then.
    const isRight = count === null && before && before.count !== null && before.at >= this.changedAt;
    this.known.set(key, { ...(isRight ? before : { count, at: start }), askedAt: this.now(), isSlow });
  }

  /** The numbers that are right, as far as the page knows. */
  shown(lists: readonly Filters[]): Record<string, number> {
    return Object.fromEntries(
      lists.flatMap((list) => {
        const key = keyOfList(list);
        const known = this.known.get(key);
        // The others get a new number in the same round.
        const isOld = known?.isSlow && known.at < this.changedAt;
        return known && known.count !== null && !isOld ? [[key, known.count]] : [];
      }),
    );
  }

  /** Milliseconds until the next list can be asked alone. */
  next(lists: readonly Filters[]): number {
    return Math.max(0, this.quietUntil - this.now(), Math.min(...lists.map((list) => this.waits(list))));
  }

  private waits(list: Filters): number {
    const known = this.known.get(keyOfList(list));
    if (!known?.isSlow || (known.count !== null && known.at >= this.changedAt))
      return Number.POSITIVE_INFINITY;
    return known.askedAt + restOfSlow - this.now();
  }
}

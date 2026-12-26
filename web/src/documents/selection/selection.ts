/** Which documents the user has chosen in the list. It covers all pages without loading them (#150). */

import type { Filters } from '../list-address.ts';

/**
 * Without `isAll`, `ids` are the chosen documents. With it, everything that matches the filter is chosen, and
 * `ids` are the ones that the user has taken out again. The API takes both forms.
 */
export interface Chosen {
  isAll: boolean;
  ids: ReadonlySet<number>;
}

export const nothing: Chosen = { isAll: false, ids: new Set() };
export const everything: Chosen = { isAll: true, ids: new Set() };

export const isChosen = ({ isAll, ids }: Chosen, id: number): boolean => ids.has(id) !== isAll;

/** `total` is the number of documents that match the filter. */
export const countOf = ({ isAll, ids }: Chosen, total: number): number =>
  isAll ? Math.max(total - ids.size, 0) : ids.size;

/** Chooses single documents, or takes them out. */
export function withChanges(chosen: Chosen, changes: ReadonlyMap<number, boolean>): Chosen {
  const ids = new Set(chosen.ids);
  for (const [id, wanted] of changes) {
    if (wanted === chosen.isAll) ids.delete(id);
    else ids.add(id);
  }
  return { ...chosen, ids };
}

/** Asks the server for the IDs that match a filter, in the order of the list. With `among`, only for these. */
export type AskIds = (filters: Filters, among?: readonly number[]) => Promise<number[]>;

/** What is left of a choice when the filter changes, or when somebody has changed the documents. */
export async function matching(chosen: Chosen, before: Filters, now: Filters, ask: AskIds): Promise<Chosen> {
  const { isAll, ids } = chosen;
  const isSame = JSON.stringify(before) === JSON.stringify(now);
  // Everything in the archive, and then a filter: that is everything that matches the filter.
  if (!isAll || isSame || Object.keys(before).length === 0) {
    const left = new Set(ids.size ? await ask(now, [...ids]) : []);
    // The answer has the order of the list. Who joins documents wants the order of the clicks.
    return { isAll, ids: new Set([...ids].filter((id) => left.has(id))) };
  }
  const [old, matches] = await Promise.all([ask(before), ask(now)]);
  const left = new Set(old.filter((id) => !ids.has(id)));
  return { isAll: false, ids: new Set(matches.filter((id) => left.has(id))) };
}

type State = 'ready' | 'checking' | 'failed';

export interface Selected {
  chosen: Chosen;
  /** Only a ready choice is right for the filter of the list. An action has to wait for it. */
  state: State;
  /** Why the check has failed. */
  error?: unknown;
}

/** Keeps the choice while the user looks at other pages of the list or opens a document. */
export class SelectionStore {
  #selected: Selected = { chosen: nothing, state: 'ready' };
  /** The choice before the present check, the filter that it is right for, and the clicks since then. */
  #base = nothing;
  #filters: Filters = {};
  #clicks: ReadonlyMap<number, boolean>[] = [];
  /** The filter of the list, the question for it, and the time of the answer that was seen last. */
  #wanted: Filters = {};
  /** How many documents match it. Nobody knows this before the first answer. */
  #total = Number.POSITIVE_INFINITY;
  #seen = { question: '', time: 0 };
  #check = 0;
  readonly #listeners = new Set<() => void>();
  readonly #ask: AskIds;

  constructor(ask: AskIds) {
    this.#ask = ask;
  }

  current = (): Selected => this.#selected;

  subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => void this.#listeners.delete(listener);
  };

  #set(selected: Selected): void {
    this.#selected = selected;
    for (const listener of this.#listeners) listener();
  }

  change(changes: ReadonlyMap<number, boolean>): void {
    if (!changes.size) return;
    const chosen = withChanges(this.#selected.chosen, changes);
    // A check that is still running looks at the clicks itself.
    if (this.#selected.state !== 'ready') {
      this.#clicks.push(changes);
      this.#set({ ...this.#selected, chosen });
      return;
    }
    this.#base = this.#withoutEmpty(chosen);
    this.#set({ ...this.#selected, chosen: this.#base });
  }

  /**
   * "The whole list" without a document is no choice any more. Otherwise the next document that comes into the list
   * would be chosen without a click, for example after another tab has deleted all others.
   */
  #withoutEmpty(chosen: Chosen): Chosen {
    return chosen.isAll && !countOf(chosen, this.#total) ? nothing : chosen;
  }

  /** Takes another choice. It is right for this filter, or for the one of the list. */
  replace(chosen: Chosen, filters: Filters = this.#wanted): void {
    // An older check does not matter any more.
    this.#check += 1;
    if (JSON.stringify(filters) !== JSON.stringify(this.#wanted)) this.#total = Number.POSITIVE_INFINITY;
    this.#wanted = filters;
    this.#clicks = [];
    this.#finish(chosen);
  }

  /** The list has an answer. Documents that do not match any more leave the choice. */
  follow(filters: Filters, question: string, time: number, total: number): void {
    const isNewer = question === this.#seen.question && time > this.#seen.time;
    const isOtherFilter = JSON.stringify(filters) !== JSON.stringify(this.#wanted);
    this.#seen = { question, time };
    this.#wanted = filters;
    this.#total = total;
    // Not after a comparison: the next document can come before its answer.
    if (!total && this.#selected.chosen.isAll) this.replace(nothing, filters);
    else if (isOtherFilter || isNewer) void this.compare();
  }

  #finish(base: Chosen): void {
    this.#filters = this.#wanted;
    const chosen = this.#withoutEmpty(this.#clicks.reduce(withChanges, base));
    this.#clicks = [];
    this.#base = chosen;
    this.#set({ chosen, state: 'ready' });
  }

  compare = async (): Promise<void> => {
    this.#check += 1;
    const check = this.#check;
    const { chosen } = this.#selected;
    if (!chosen.isAll && !chosen.ids.size) return this.#finish(nothing);
    if (!this.#base.isAll || !Object.keys(this.#filters).length) {
      // The earlier clicks have to match the filter too.
      this.#base = chosen;
      this.#clicks = [];
    }
    this.#set({ chosen, state: 'checking' });
    try {
      const left = await matching(this.#base, this.#filters, this.#wanted, this.#ask);
      if (check === this.#check) this.#finish(left);
    } catch (error) {
      if (check === this.#check) this.#set({ chosen: this.#selected.chosen, state: 'failed', error });
    }
  };
}

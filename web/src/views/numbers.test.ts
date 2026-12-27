import { beforeEach, describe, expect, it } from 'vitest';
import type { Filters } from '../documents/list-address.ts';
import { keyOfList, Numbers, restOfSlow } from './numbers.ts';

const list = (id: number): Filters => ({ tags__id__all: String(id) });
const { signal } = new AbortController();

describe('the numbers of the views', () => {
  let time = 0;
  /** What the server would count, and how long it needs for each list. It has 5 seconds for a request. */
  let counts: Record<string, { count: number | null; takes?: number }> = {};
  let asked: string[][] = [];
  let numbers: Numbers;

  beforeEach(() => {
    time = 1_000_000;
    counts = {};
    asked = [];
    numbers = new Numbers(
      async (lists) => {
        const names = lists.map(({ tags__id__all: id = '' }) => id);
        asked.push(names);
        let left = 5000;
        return names.map((name) => {
          const { count = null, takes = 0 } = counts[name] ?? {};
          const isDone = takes <= left;
          const needed = Math.min(takes, left);
          left -= needed;
          time += needed;
          return isDone ? count : null;
        });
      },
      () => time,
    );
  });
  const all = [list(1), list(2), list(3)];
  const round = async (lists = all) => Object.values(await numbers.round(lists, signal));

  it('come with one request, and a wrong list has none', async () => {
    counts = { 1: { count: 8 }, 3: { count: 0 } };
    expect(await numbers.round(all, signal)).toEqual({ [keyOfList(list(1))]: 8, [keyOfList(list(3))]: 0 });
    expect(asked).toEqual([['1', '2', '3']]);
  });

  it('do not depend on the order of the filters', () => {
    expect(keyOfList({ text: 'a', ordering: 'b' })).toBe(keyOfList({ ordering: 'b', text: 'a' }));
  });

  it('come with a second request for more than fifty lists', async () => {
    const many = Array.from({ length: 51 }, (_, index) => list(index + 1));
    await round(many);
    expect(asked.map((names) => names.length)).toEqual([50, 1]);
  });

  it('come with several requests when the time of one is over', async () => {
    counts = { 1: { count: 1, takes: 3000 }, 2: { count: 2, takes: 3000 }, 3: { count: 3, takes: 3000 } };
    expect(await round()).toEqual([1, 2, 3]);
    expect(asked).toEqual([['1', '2', '3'], ['2', '3'], ['3']]);
  });

  /** Nothing can count this one in 5 seconds. */
  const endless = { count: 5, takes: 60_000 };

  it('of a slow list come later, when it is asked alone', async () => {
    counts = { 1: { count: 8 }, 2: endless, 3: { count: 1 } };
    // The second request says that the list is slow, and that it was not only the last one.
    expect(await round([list(1), list(3), list(2)])).toEqual([8, 1]);
    expect(asked).toEqual([['1', '3', '2'], ['2']]);
    asked = [];
    expect(numbers.next(all)).toBe(restOfSlow);
    // The others go on without it.
    time += 60_000;
    numbers.changedSince(time);
    expect(await round()).toEqual([8, 1]);
    time += restOfSlow;
    expect(numbers.next(all)).toBe(0);
    counts[2] = { count: 5, takes: 4500 };
    expect(await round()).toEqual([8, 5, 1]);
    expect(asked).toEqual([['1', '3'], ['1', '3'], ['2']]);
    // Without a change, there is nothing to ask again for.
    expect(numbers.next(all)).toBe(Number.POSITIVE_INFINITY);
    time += restOfSlow;
    expect(await round()).toEqual([8, 5, 1]);
    expect(asked.at(-1)).toEqual(['1', '3']);
    // After one, the number can be wrong.
    time += 1;
    numbers.changedSince(time);
    expect(await round()).toEqual([8, 1]);
  });

  it('of a list that is quick again come back into the common request', async () => {
    counts = { 1: { count: 8 } };
    await round([list(1), list(2)]);
    counts = { 1: { count: 8 }, 2: { count: 5 } };
    time += restOfSlow;
    expect(await round([list(1), list(2)])).toEqual([8, 5]);
    await round([list(1), list(2)]);
    expect(asked.at(-1)).toEqual(['1', '2']);
  });

  it('of slow lists are asked one after the other, with long pauses', async () => {
    counts = { 1: endless, 2: endless, 3: { count: 3 } };
    expect(await round([list(3), list(1), list(2)])).toEqual([3]);
    asked = [];
    time += restOfSlow;
    for (const id of [1, 2]) counts[id] = { count: id, takes: 4000 };
    expect(await round()).toEqual([1, 3]);
    expect(numbers.next(all)).toBe(40_000);
    // A message can come before, but the slow list waits.
    time += 10_000;
    expect(await round()).toEqual([1, 3]);
    expect(asked).toEqual([['3'], ['1'], ['3']]);
    time += 40_000;
    expect(await round()).toEqual([1, 2, 3]);
  });

  it('of a slow list are old when something changes while the server counts', async () => {
    counts = { 1: { count: 5, takes: 60_000 } };
    await round([list(1)]);
    time += restOfSlow;
    counts = { 1: { count: 5, takes: 3000 } };
    const change = time + 1000;
    expect(await round([list(1)])).toEqual([5]);
    numbers.changedSince(change);
    expect(numbers.shown([list(1)])).toEqual({});
    expect(numbers.next([list(1)])).toBe(restOfSlow);
    // A change right before the question is in the number.
    time += restOfSlow;
    numbers.changedSince(time);
    expect(await round([list(1)])).toEqual([5]);
    expect(numbers.next([list(1)])).toBe(Number.POSITIVE_INFINITY);
  });

  it('from the page are as old as its question, and never replace a newer one', async () => {
    counts = { 1: { count: 5, takes: 60_000 } };
    await round([list(1)]);
    expect(numbers.tell(list(1), 12, time)).toBe(true);
    expect(numbers.tell(list(1), 11, time - 1)).toBe(false);
    expect(numbers.shown([list(1)])).toEqual({ [keyOfList(list(1))]: 12 });
    numbers.changedSince(time + 1);
    expect(numbers.shown([list(1)])).toEqual({});
  });

  it('can come from the page itself, and stay until something changes', async () => {
    numbers.tell(list(1), 12, time);
    expect(numbers.shown(all)).toEqual({ [keyOfList(list(1))]: 12 });
    counts = { 2: { count: 3 } };
    expect(await round()).toEqual([12, 3]);
    time += 1;
    numbers.changedSince(time);
    expect(await round()).toEqual([3]);
  });

  it('of two views with the same documents are asked once', async () => {
    counts = { 1: { count: 8 } };
    expect(await round([list(1), list(1)])).toEqual([8]);
    expect(asked).toEqual([['1']]);
  });
});

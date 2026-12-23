import { expect, test } from 'vitest';
import { beside, follow, isNearEdge, type Part, pageAround, withOpen } from './walk.ts';

const whole = (...ids: number[]): Part => ({ ids, start: 0, count: ids.length });

test('the page around a page has a hundred documents more on both sides', () => {
  for (const pageSize of [10, 25, 50, 100, 250])
    for (const page of [1, 2, 3, 7, 40, 399, 2000]) {
      const around = pageAround(page, pageSize);
      const more = Math.max(100, pageSize);
      const start = (around.page - 1) * around.pageSize;
      expect(start).toBeLessThanOrEqual(Math.max(0, (page - 1) * pageSize - more));
      expect(start + around.pageSize).toBeGreaterThanOrEqual(page * pageSize + more);
      // The server must not count half of the archive for it.
      expect(around.pageSize).toBeLessThanOrEqual(3 * (pageSize + 2 * more));
    }
});

test('the neighbors are those of the list', () => {
  const list = whole(1, 2, 3);
  const order = follow([], 2, list);
  expect(beside(order, 2, list)).toEqual({ previous: 1, next: 3 });
  expect(beside(order, 1, list)).toEqual({ previous: undefined, next: 2 });
  expect(beside(order, 3, list)).toEqual({ previous: 2, next: undefined });
  expect(beside(order, 9, list)).toEqual({});
});

test('a document that leaves the list keeps its neighbors, and others that left are not among them', () => {
  const order = follow([], 3, whole(1, 2, 3, 4, 5, 6));
  const list = whole(1, 5, 6);
  expect(follow(order, 3, list)).toBe(order);
  expect(beside(order, 3, list)).toEqual({ previous: 1, next: 5 });
});

test('documents that arrive before the open one do not lead back', () => {
  const order = follow([], 3, whole(1, 2, 3, 4));
  const list = whole(7, 8, 9, 1, 2, 3, 4);
  expect(follow(order, 3, list)).toBe(list.ids);
  expect(beside(list.ids, 3, list)).toEqual({ previous: 2, next: 4 });
});

test('a document that a save has moved goes on at its old place', () => {
  const order = follow([], 3, whole(1, 2, 3, 4, 5));
  for (const list of [whole(1, 2, 4, 5, 3), whole(3, 1, 2, 4, 5)]) {
    expect(follow(order, 3, list)).toBe(order);
    expect(beside(order, 3, list)).toEqual({ previous: 2, next: 4 });
  }
});

test('behind the last known document comes what has arrived there', () => {
  const order = follow([], 3, whole(1, 2, 3));
  expect(beside(order, 3, whole(1, 2, 8, 9))).toEqual({ previous: 2, next: 8 });
  expect(beside(follow([], 1, whole(1, 2, 3)), 1, whole(8, 9, 2, 3))).toEqual({ previous: 9, next: 2 });
});

test('when nothing known is in sight, the old order counts, but not when the list is empty', () => {
  const order = follow([], 2, whole(1, 2, 3));
  expect(beside(order, 2, { ids: [70, 71], start: 200, count: 900 })).toEqual({ previous: 1, next: 3 });
  expect(beside(order, 2, undefined)).toEqual({ previous: 1, next: 3 });
  expect(beside(order, 2, whole())).toEqual({});
  expect(beside(order, 2, whole(2))).toEqual({});
});

test('an open document that has left the list gets its place next to the one before', () => {
  const next = { id: 2, isBefore: true };
  expect(withOpen([1, 2, 4], 3, next)).toEqual([1, 2, 3, 4]);
  expect(withOpen([1, 2, 4], 3, { id: 4, isBefore: false })).toEqual([1, 2, 3, 4]);
  expect(beside(withOpen([1, 2, 4], 3, next), 3, whole(1, 2, 4))).toEqual({ previous: 2, next: 4 });
  // The same order stays the same object, or the page would draw itself again and again.
  for (const [order, origin] of [
    [[1, 2, 3], next],
    [[1, 4], next],
    [[1, 2, 4], undefined],
  ] as const)
    expect(withOpen(order, 3, origin)).toBe(order);
});

test('a place near the edge of a part needs another part, unless the list ends there', () => {
  const ids = Array.from({ length: 300 }, (_, id) => id);
  const middle = { ids, start: 600, count: 5000 };
  expect(isNearEdge(middle, 3)).toBe(true);
  expect(isNearEdge(middle, 150)).toBe(false);
  expect(isNearEdge(middle, 297)).toBe(true);
  expect(isNearEdge({ ids, start: 0, count: 300 }, 0)).toBe(false);
  expect(isNearEdge({ ids, start: 0, count: 300 }, 299)).toBe(false);
});

import { expect, test } from 'vitest';
import { arranged, change, mayPlan, original, plan } from './plan.ts';

test('a split follows its page and cannot reappear after reaching the end', () => {
  const marked = change(original(3), 'split', 2);
  const moved = arranged([2, 1, 3], marked);
  expect(plan(moved, 3).operations.map((item) => item.doc)).toEqual([0, 1, 1]);
  const last = arranged([1, 3, 2], moved);
  expect(plan(arranged([1, 2, 3], last), 3)).toMatchObject({ changed: false, parts: 1 });
  expect(plan(change(marked, 'remove', 3), 3).parts).toBe(1);
});

test('selection changes no pages until the operation and survives reordering', () => {
  const first = change(original(3), 'select', 1);
  const selected = change(first, 'select', 3);
  expect(plan(selected, 3).changed).toBe(false);
  const moved = arranged([3, 1, 2], selected);
  expect(plan(change(moved, -90), 3).operations).toEqual([
    { page: 3, rotate: 270, doc: 0 },
    { page: 1, rotate: 270, doc: 0 },
    { page: 2, rotate: 0, doc: 0 },
  ]);
  const left = change(moved, 'remove');
  expect(left).toEqual([original(3)[1]]);
  expect(plan(change(left, 'remove', 2), 3)).toEqual({ operations: [], changed: true, parts: 0 });
});

test('bound the page count before allocating the plan', () => {
  expect(mayPlan(100_000)).toBe(true);
  expect(mayPlan(100_001)).toBe(false);
  expect(mayPlan(Number.MAX_SAFE_INTEGER)).toBe(false);
  expect(mayPlan(0)).toBe(false);
});

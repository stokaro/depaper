import { expect, it } from 'vitest';
import { nameFrom, nextOrder, orderFrom, orderText, withLabelOrder, withName } from './address.ts';
import type { Label } from './kinds.ts';
import { alsoGone, rowsOf } from './rows.ts';

const label = (id: number, children: Label[] = []): Label => ({
  id,
  name: `Label ${id}`,
  slug: '',
  match: '',
  matching_algorithm: 6,
  is_insensitive: true,
  owner: null,
  children,
});

const tree = [label(1, [label(2, [label(3)]), label(4)]), label(5)];

it('shows each tag before the ones below it', () => {
  expect(rowsOf(tree).map(({ id, level, below }) => [id, level, below])).toEqual([
    [1, 1, [2, 3, 4]],
    [2, 2, [3]],
    [3, 3, []],
    [4, 2, []],
    [5, 1, []],
  ]);
});

it('counts a tag once that goes away with another one', () => {
  const [first, second, third, , last] = rowsOf(tree);
  if (!first || !second || !third || !last) throw new Error('The tree is too small');
  expect(alsoGone([first])).toEqual([2, 3, 4]);
  expect(alsoGone([first, second])).toEqual([3, 4]);
  expect(alsoGone([second, third])).toEqual([]);
  expect(alsoGone([last])).toEqual([]);
});

it('sorts up, then down, and then not at all', () => {
  const up = nextOrder(undefined, 'name');
  const down = nextOrder(up, 'name');
  expect([up, down].map((order) => order && orderText(order))).toEqual(['name', '-name']);
  expect(nextOrder(down, 'name')).toBeUndefined();
  expect(nextOrder(down, 'document_count')).toEqual({ field: 'document_count', descending: false });
});

it('reads the order and the filter from the address', () => {
  const address = new URLSearchParams('sort=color&reverse=1&page=3&name=+tax+');
  expect(orderFrom(address, 'tags')).toEqual({ field: 'color', descending: true });
  expect(orderFrom(address, 'correspondents')).toBeUndefined();
  expect(orderFrom(new URLSearchParams('sort=owner'), 'tags')).toBeUndefined();
  expect(nameFrom(address)).toBe('tax');
  expect(withName(address, '').toString()).toBe('sort=color&reverse=1');
  expect(withLabelOrder(address, undefined).toString()).toBe('name=+tax+');
});

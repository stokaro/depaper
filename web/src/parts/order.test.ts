import { describe, expect, it } from 'vitest';
import { moved, movedBeside } from './order.ts';

describe('an order', () => {
  it('changes by one place', () => {
    expect(moved([1, 2, 3], 2, 1)).toEqual([1, 3, 2]);
    expect(moved([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
  });

  it.each([
    [1, 3, 'after', [2, 3, 1]],
    [1, 3, 'before', [2, 1, 3]],
    [3, 1, 'before', [3, 1, 2]],
    [3, 1, 'after', [1, 3, 2]],
    [2, 2, 'after', [1, 2, 3]],
  ] as const)('changes when %i is dropped at %i, %s it', (id, other, side, order) => {
    expect(movedBeside([1, 2, 3], id, other, side)).toEqual(order);
  });
});

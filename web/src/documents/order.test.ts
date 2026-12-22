import { describe, expect, it } from 'vitest';
import { orderFrom, orderParameters } from './order.ts';

describe('the order in the address', () => {
  it('is newest first when the address names none or an unknown one', () => {
    const newest = { field: 'created', descending: true };
    expect(orderFrom(new URLSearchParams())).toEqual(newest);
    expect(orderFrom(new URLSearchParams('sort=custom_field_9'))).toEqual(newest);
  });

  it('is ascending unless reverse is 1', () => {
    expect(orderFrom(new URLSearchParams('sort=title'))).toEqual({ field: 'title', descending: false });
    expect(orderFrom(new URLSearchParams('sort=title&reverse=1')).descending).toBe(true);
  });

  it('changes without touching the filters', () => {
    const address = new URLSearchParams('tags__id__all=3,4&sort=title&reverse=1');
    const next = orderParameters(address, { field: 'page_count', descending: false });
    expect(Object.fromEntries(next)).toEqual({ tags__id__all: '3,4', sort: 'page_count' });
  });
});

import { describe, expect, it, vi } from 'vitest';
import { filtersFrom, orderFrom, orderParameters, unknownFilters } from './order.ts';

vi.mock('../api/parameters.ts', () => ({ documentParameters: ['page_size', 'fields', 'tags__id__all'] }));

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

describe('the filters in the address', () => {
  const address = new URLSearchParams(
    'tags__id__all=3&sort=title&page=2&view=1&nope=1&nope=2&fields=id&page_size=1',
  );

  it('go to the API only if it knows them and they do not change the form of the answer', () => {
    expect(filtersFrom(address)).toEqual({ tags__id__all: '3' });
  });

  it('are named once if they do nothing', () => {
    expect(unknownFilters(address)).toEqual(['nope', 'fields', 'page_size']);
    expect(unknownFilters(new URLSearchParams('tags__id__all=3&sort=title&reverse=1'))).toEqual([]);
  });
});

import { describe, expect, it, vi } from 'vitest';
import {
  filtersFrom,
  membersOf,
  orderFrom,
  orderingOf,
  orderOfServer,
  pageFrom,
  searchText,
  unusedFilters,
  withFilters,
  withOrder,
  withoutFilters,
  withPage,
} from './list-address.ts';

vi.mock('../api/parameters.ts', () => ({
  documentParameters: {
    page: 'string',
    page_size: 'integer',
    fields: 'string',
    tags__id__all: 'string',
    correspondent__id__none: 'string',
    is_in_inbox: 'boolean',
    text: 'string',
  },
}));

const address = (text: string) => new URLSearchParams(text);

describe('the order in the address', () => {
  it('is left to the server when the address names none or an unknown one', () => {
    expect(orderFrom(address(''))).toBeUndefined();
    expect(orderFrom(address('sort=custom_field_x'))).toBeUndefined();
    expect(orderOfServer({})).toEqual({ field: 'created', descending: true });
    expect(orderOfServer({ text: 'rent' })).toEqual({ field: 'score', descending: true });
  });

  it('is ascending unless reverse is 1', () => {
    expect(orderFrom(address('sort=title'))).toEqual({ field: 'title', descending: false });
    expect(orderFrom(address('sort=title&reverse=1'))?.descending).toBe(true);
    expect(orderFrom(address('sort=custom_field_9&reverse=1'))).toEqual({
      field: 'custom_field_9',
      descending: true,
    });
  });

  it('knows a relevance only during a search', () => {
    expect(orderFrom(address('sort=score'))).toBeUndefined();
    expect(orderFrom(address('sort=score&text=rent'))?.field).toBe('score');
  });

  it('belongs to the documents of a search, because only the relevance leaves the weak ones out', () => {
    const search = { text: 'rent' };
    const order = (field: 'score' | 'title' | 'added', descending = false) => ({ field, descending });
    expect(membersOf(search, undefined)).toBe(search);
    expect(membersOf(search, order('score', true))).toBe(search);
    // Two of the other orders have the same documents.
    expect(membersOf(search, order('title'))).toEqual({ text: 'rent', ordering: '-created' });
    expect(membersOf(search, order('added', true))).toEqual(membersOf(search, order('title')));
    const filter = { tags__id__all: '3' };
    expect(membersOf(filter, order('title'))).toBe(filter);
  });

  it('is the newest first when the query has only periods, because all of them fit equally well', () => {
    const [period, words] = [{ query: 'created:"this month"' }, { query: 'rent,created:"this month"' }];
    expect([orderingOf(period, undefined), orderingOf(words, undefined)]).toEqual(['-created', undefined]);
    expect(orderingOf({ tags__id__all: '3' }, undefined)).toBeUndefined();
    // A chosen order always wins.
    const title = { field: 'title', descending: false } as const;
    expect([orderingOf(period, title), orderingOf(words, title)]).toEqual(['title', 'title']);
    expect([orderOfServer(period).field, orderOfServer(words).field]).toEqual(['created', 'score']);
    expect(orderFrom(address('sort=score&query=created:"today"'))).toBeUndefined();
    // In both orders, the list has the same documents.
    expect(membersOf(period, undefined)).toEqual({ ...period, ordering: '-created' });
    expect(membersOf(period, title)).toEqual(membersOf(period, undefined));
    expect(membersOf(words, undefined)).toBe(words);
  });

  it('changes without touching the filters, and goes to the first page', () => {
    const before = address('tags__id__all=3,4&sort=title&reverse=1&page=3');
    expect(searchText(withOrder(before, { field: 'page_count', descending: false }))).toBe(
      '?tags__id__all=3,4&sort=page_count',
    );
    expect(searchText(withOrder(before, undefined))).toBe('?tags__id__all=3,4');
  });
});

describe('the page in the address', () => {
  it('is the first one when the number makes no sense', () => {
    expect(['page=2', 'page=0', 'page=-1', 'page=x', ''].map((text) => pageFrom(address(text)))).toEqual([
      2, 1, 1, 1, 1,
    ]);
  });

  it('has no number for the first one', () => {
    expect(searchText(withPage(address('sort=title&page=3'), 1))).toBe('?sort=title');
    expect(searchText(withPage(address('sort=title'), 4))).toBe('?sort=title&page=4');
  });
});

describe('the filters in the address', () => {
  const mixed = address('tags__id__all=3&sort=title&page=2&view=1&nope=1&nope=2&fields=id&page_size=1');

  it('go to the API only if it knows them and they do not change the form of the answer', () => {
    expect(filtersFrom(mixed)).toEqual({ tags__id__all: '3' });
  });

  it('are named once if they do nothing', () => {
    expect(unusedFilters(mixed)).toEqual({ unknown: ['nope', 'fields', 'page_size'], wrong: [] });
    expect(unusedFilters(address('tags__id__all=3&sort=title&reverse=1&text='))).toEqual({
      unknown: [],
      wrong: [],
    });
  });

  it('do nothing with a value that the server leaves out', () => {
    const wrong = address('tags__id__all=3,x&correspondent__id__none=abc&is_in_inbox=maybe');
    expect(filtersFrom(wrong)).toEqual({});
    expect(unusedFilters(wrong)).toEqual({
      unknown: [],
      wrong: ['tags__id__all = 3,x', 'correspondent__id__none = abc', 'is_in_inbox = maybe'],
    });
  });

  it('take the numbers of the reference for yes and no', () => {
    expect(filtersFrom(address('is_in_inbox=1'))).toEqual({ is_in_inbox: 'true' });
    expect(filtersFrom(address('is_in_inbox=0'))).toEqual({ is_in_inbox: 'false' });
  });

  it('change together with the page', () => {
    expect(searchText(withFilters(mixed, ['tags__id__all'], { text: 'rent' }))).toBe(
      '?sort=title&view=1&nope=1&nope=2&fields=id&page_size=1&text=rent',
    );
    expect(searchText(withoutFilters(mixed))).toBe('?sort=title&view=1');
  });
});

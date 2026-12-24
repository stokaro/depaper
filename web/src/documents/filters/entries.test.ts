import { describe, expect, it } from 'vitest';
import { findEntries, onlyEntry, sortEntries } from './entries.ts';

const none = new Set<number>();
const names = (entries: { name: string }[]) => entries.map(({ name }) => name);

describe('the entries of a filter menu', () => {
  it('begin with the chosen ones, then those with documents, each part by name', () => {
    const sources = ['delta', 'Beta', 'alpha', 'Gamma'].map((name, id) => ({ id, name }));
    const entries = sortEntries(
      sources,
      new Map([
        [1, 4],
        [3, 2],
      ]),
      new Set([0]),
      ['en'],
    );
    expect(names(entries)).toEqual(['delta', 'Beta', 'Gamma', 'alpha']);
    expect(entries.map(({ count }) => count)).toEqual([0, 4, 2, 0]);
  });

  it('keep a tag below its parent, and move both up together', () => {
    const tags = [
      { id: 1, name: 'House', parent: null },
      { id: 2, name: 'Roof', parent: 1 },
      { id: 3, name: 'Car', parent: null },
      { id: 4, name: 'Of a private parent', parent: 99 },
    ];
    const entries = sortEntries(tags, new Map([[3, 5]]), new Set([2]), ['en']);
    expect(names(entries)).toEqual(['House', 'Roof', 'Car', 'Of a private parent']);
    expect(entries[1]?.above).toEqual(['House']);
  });

  it('survive 5,000 tags', () => {
    const tags = Array.from({ length: 5000 }, (_, id) => ({
      id,
      name: `Tag ${id}`,
      parent: id ? id >> 1 : null,
    }));
    expect(sortEntries(tags, new Map(), none, ['en'])).toHaveLength(5000);
  });

  it('are found without accents and case, with the words in any order', () => {
    const entries = sortEntries(
      ['Müller GmbH', 'Straßenbau', 'Miller'].map((name, id) => ({ id, name })),
      new Map(),
      none,
      ['de'],
    );
    expect(names(findEntries(entries, 'muller'))).toEqual(['Müller GmbH']);
    expect(names(findEntries(entries, 'GMBH müll'))).toEqual(['Müller GmbH']);
    expect(names(findEntries(entries, 'strasse'))).toEqual(['Straßenbau']);
    expect(findEntries(entries, ' ')).toHaveLength(3);
  });

  it('give one to Enter if it is the only one or has exactly this name', () => {
    const entries = sortEntries(
      ['Tax', 'Tax 2025'].map((name, id) => ({ id, name })),
      new Map(),
      none,
      ['en'],
    );
    expect(onlyEntry(findEntries(entries, 'tax'), 'tax')?.name).toBe('Tax');
    expect(onlyEntry(findEntries(entries, 'ta'), 'ta')).toBeUndefined();
    expect(onlyEntry(findEntries(entries, '25'), '25')?.name).toBe('Tax 2025');
    expect(onlyEntry(entries.slice(0, 1), '')).toBeUndefined();
  });
});

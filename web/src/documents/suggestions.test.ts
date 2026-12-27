import { describe, expect, it } from 'vitest';
import type { Tag } from '../api/client.ts';
import { countOf, offersOf } from './suggestions.ts';

const names = (...ids: number[]) =>
  new Map<number, Tag>(
    ids.map((id) => [
      id,
      { id, name: `Name ${id}`, parent: null, is_inbox_tag: false, color: '#000000', text_color: '#ffffff' },
    ]),
  );

const known = {
  correspondent: names(1, 2, 3),
  document_type: names(4, 5),
  storage_path: names(6),
  tag: names(7, 8, 9),
};

const answer = {
  correspondents: [2, 1],
  document_types: [4],
  storage_paths: [6],
  tags: [9, 7],
  dates: ['2026-03-09', '2026-04-01'],
};

const empty = {
  created: '2026-01-01',
  correspondent: null,
  document_type: null,
  storage_path: null,
  tags: [],
};

describe('suggestions', () => {
  it('offers everything that the document does not have, in the order of the server', () => {
    expect(offersOf(answer, empty, known)).toEqual({
      created: ['2026-03-09', '2026-04-01'],
      correspondent: [2, 1],
      document_type: [4],
      storage_path: [6],
      tags: [9, 7],
    });
  });

  it('leaves out what the form has, also before it is saved', () => {
    const values = {
      created: '2026-04-01',
      correspondent: 2,
      document_type: 4,
      storage_path: null,
      tags: [7],
    };
    expect(offersOf(answer, values, known)).toEqual({
      created: ['2026-03-09'],
      correspondent: [1],
      document_type: [],
      storage_path: [6],
      tags: [9],
    });
  });

  it('leaves no day out because of a part of a date', () => {
    const { created } = offersOf(answer, { ...empty, created: { typed: '9.3.' } }, known);
    expect(created).toEqual(['2026-03-09', '2026-04-01']);
  });

  it('leaves out an ID without a name, and a kind that the user may not see', () => {
    const some = { ...known, correspondent: names(1), document_type: null, storage_path: undefined };
    expect(offersOf({ ...answer, tags: [70, 8] }, empty, some)).toMatchObject({
      correspondent: [1],
      document_type: [],
      storage_path: [],
      tags: [8],
    });
  });

  it('offers the value that made room for one, as the first one and only once', () => {
    const replaced = { created: '2020-02-02', correspondent: 3, document_type: 4, storage_path: 60 };
    const values = { ...empty, created: '2026-03-09', correspondent: 2 };
    expect(offersOf(answer, values, known, replaced)).toMatchObject({
      created: ['2020-02-02', '2026-04-01'],
      correspondent: [3, 1],
      document_type: [4],
      // The user may not see this one, and can go back to it all the same.
      storage_path: [60, 6],
    });
    expect(offersOf(answer, { ...values, correspondent: 3 }, known, replaced).correspondent).toEqual([2, 1]);
  });

  it('counts only the fields on the page', () => {
    const offers = offersOf(answer, empty, known);
    expect(countOf(offers, ['created', 'correspondent', 'document_type', 'storage_path', 'tags'])).toBe(8);
    expect(countOf(offers, ['created', 'tags'])).toBe(4);
    expect(countOf(offers, [])).toBe(0);
  });
});

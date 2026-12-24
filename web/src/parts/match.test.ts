import { expect, test } from 'vitest';
import { hasWords, named } from './match.ts';

const items = ['Bank', 'Banking', 'bank', 'Müller', 'Cobalt', 'Twice', 'Twice'].map((name, id) => ({
  id,
  name,
}));
const ids = (text: string) => named(items, text).map(({ id }) => id);

test('a name counts without regard to upper and lower case and to spaces around it', () => {
  expect(ids(' COBALT ')).toEqual([4]);
  expect(ids('mu\u0308ller')).toEqual([3]);
});

test('a part of a name and a name without its accent are not the name', () => {
  expect(ids('Cob')).toEqual([]);
  expect(ids('Muller')).toEqual([]);
});

test('several entries with one name stay open, unless one is written in this way', () => {
  expect(ids('BANK')).toEqual([0, 2]);
  expect(ids('bank')).toEqual([2]);
  expect(ids('twice')).toEqual([5, 6]);
});

test('a search needs all words, in any order and without accents', () => {
  expect(hasWords('House › Rent 2026', 'rent house')).toBe(true);
  expect(hasWords('Straße nach Köln', 'koln strasse')).toBe(true);
  expect(hasWords('House › Rent 2026', 'rent 2027')).toBe(false);
  expect(hasWords('House', '  ')).toBe(true);
});

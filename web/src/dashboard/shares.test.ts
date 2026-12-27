import { expect, it } from 'vitest';
import { sharesOf, typeName } from './shares.ts';

const counts = (...numbers: number[]) =>
  numbers.map((mime_type_count, index) => ({ mime_type: `type/${index}`, mime_type_count }));

it('five types have their own share, and the rest is one', () => {
  const shares = sharesOf(counts(1, 50, 20, 10, 10, 5, 4));
  expect(shares.map(({ type, count }) => [type, count])).toEqual([
    ['type/1', 50],
    ['type/2', 20],
    ['type/3', 10],
    ['type/4', 10],
    ['type/5', 5],
    [undefined, 5],
  ]);
  expect(shares.reduce((sum, { part }) => sum + part, 0)).toBeCloseTo(1);
});

it('one type or none has no share', () => {
  expect(sharesOf(counts(7))).toEqual([]);
  expect(sharesOf([])).toEqual([]);
  expect(sharesOf(counts(0, 0))).toEqual([]);
  expect(sharesOf(counts(1, 1))).toHaveLength(2);
});

it('a type has the name that people know, or its own', () => {
  expect(typeName('application/pdf')).toBe('PDF');
  expect(typeName('application/x-other')).toBe('application/x-other');
});

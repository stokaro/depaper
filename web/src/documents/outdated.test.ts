import { expect, it } from 'vitest';
import { isOutdated } from './outdated.ts';

it('a list is outdated when its number or its newest document has changed', () => {
  const list = { count: 3, results: [{ id: 7, modified: 'monday' }] };
  expect(isOutdated(list, { count: 3, id: 7, modified: 'monday' })).toBe(false);
  expect(isOutdated(list, { count: 3, id: 7, modified: 'tuesday' })).toBe(true);
  expect(isOutdated(list, { count: 4, id: 9, modified: 'tuesday' })).toBe(true);
  // The newest one can be on another page.
  expect(isOutdated(list, { count: 3, id: 9, modified: 'tuesday' })).toBe(false);
});

import { expect, test } from 'vitest';
import { daysLeft } from './days.ts';

const deleted = Date.UTC(2026, 11, 1, 10, 30);
const hour = 60 * 60 * 1000;

test.each([
  ['a moment ago', 0, 30],
  ['an hour less than a day ago', 23, 30],
  ['a day ago', 24, 29],
  ['29 days ago', 29 * 24, 1],
  ['an hour less than 30 days ago', 30 * 24 - 1, 1],
  ['30 days ago', 30 * 24, 0],
  ['a year ago, because the server did not run', 365 * 24, 0],
  ['in an hour, for a computer whose clock is behind', -1, 30],
])('deleted %s', (_, hours, expected) => {
  expect(daysLeft(deleted, 30, deleted + hours * hour)).toBe(expected);
});

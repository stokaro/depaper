import { expect, test } from 'vitest';
import { hasDay, yearOf } from './whole-date.ts';

test('two digits mean the nearest year that is at most a few years ahead', () => {
  const years = { '24': 2024, '26': 2026, '31': 2031, '32': 1932, '87': 1987, '00': 2000, '04': 2004 };
  for (const [digits, year] of Object.entries(years)) expect(yearOf(digits, 2026)).toBe(year);
  expect(yearOf('99', 1999)).toBe(1999);
  expect(yearOf('04', 1999)).toBe(2004);
  expect(yearOf('05', 1999)).toBe(1905);
});

test('four digits mean this year, and nothing else is a year', () => {
  expect(yearOf('2024', 2026)).toBe(2024);
  expect(yearOf('0850', 2026)).toBe(850);
  // Nobody files a document from the year 24, but some people fill a field with zeros.
  for (const digits of ['024', '0024']) expect(yearOf(digits, 2026)).toBe(2024);
  for (const digits of ['', '2', '202']) expect(yearOf(digits, 2026)).toBeUndefined();
});

test('a day exists only in some months', () => {
  expect(hasDay(2025, 4, 30)).toBe(true);
  expect(hasDay(2025, 4, 31)).toBe(false);
  expect(hasDay(2024, 2, 29)).toBe(true);
  expect(hasDay(2023, 2, 29)).toBe(false);
});

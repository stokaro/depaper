import { describe, expect, it } from 'vitest';
import {
  dateNames,
  periodIn,
  periodNames,
  periods,
  restOf,
  sameQuery,
  withPeriod,
  withRest,
} from './query.ts';

describe('a query with a period', () => {
  it.each(dateNames.flatMap((date) => periodNames.map((period) => [date, period] as const)))(
    'gives %s and %s to the menu, and the rest to the text field',
    (date, period) => {
      const text = `${date}:${periods[period]}`;
      for (const query of [text, `rent,${text}`, `${text}, rent`]) {
        expect(periodIn(query, date)).toBe(period);
        expect(restOf(query).trim()).toBe(query === text ? '' : 'rent');
        // Nobody has changed anything, so each sign is still there.
        expect(withPeriod(query, date, period).replaceAll(' ', '')).toBe(query.replaceAll(' ', ''));
      }
    },
  );

  it('keeps every other date text in the text field', () => {
    for (const query of [
      'created:today',
      'created:[2024 to 2025]',
      'created:[-1 week to now}',
      'modified:"today"',
      'created:"this week"',
      'created:24,dec',
      'title:(a,created:"today")',
      '"rent,created:[-1 week to now]"',
      '"rent,created:[-1 week to now],car"',
    ]) {
      expect(restOf(query)).toBe(query);
      expect(dateNames.map((date) => periodIn(query, date))).toEqual([undefined, undefined]);
    }
  });

  it('shows a second period of the same date in the text field, so that nothing is hidden', () => {
    const query = 'created:"today",created:"this month",added:"today"';
    expect(periodIn(query, 'created')).toBe('today');
    expect(restOf(query)).toBe('created:"this month"');
  });

  it('gets another period at the place of the old one', () => {
    const query = 'created:"today",rent';
    expect(withPeriod(query, 'created', 'this-year')).toBe('created:"this year",rent');
    expect(withPeriod(query, 'added', 'yesterday')).toBe('created:"today",added:"yesterday",rent');
    expect(withPeriod(query, 'created', undefined)).toBe('rent');
    expect(withPeriod('created:"today"', 'created', undefined)).toBe('');
    expect(withPeriod(undefined, 'added', 'today')).toBe('added:"today"');
  });

  it('gets another text, and the periods stay', () => {
    expect(withRest('created:"today", rent,car', 'house')).toBe('created:"today",house');
    expect(withRest('created:"today"', 'house')).toBe('created:"today",house');
    expect(withRest('rent, created:"today"', 'house')).toBe(' created:"today",house');
    expect(withRest('rent,created:"today"', '')).toBe('created:"today"');
    expect(withRest(undefined, 'a 😀, b')).toBe('a 😀, b');
    expect(withRest('a 😀,created:"today"', 'b')).toBe('created:"today",b');
  });

  it('keeps the period also while a quote or a bracket is open', () => {
    for (const open of ['"annual', 'title:(annual', 'created:[2024 to']) {
      const query = withRest('created:"this month"', open);
      expect([periodIn(query, 'created'), restOf(query)]).toEqual(['this-month', open]);
      const other = withPeriod(open, 'added', 'today');
      expect([periodIn(other, 'added'), restOf(other)]).toEqual(['today', open]);
    }
  });

  it('means the same with its parts in another order', () => {
    expect(sameQuery('added:"today",rent,created:"today"')).toBe(
      sameQuery('rent, created:"today",added:"today"'),
    );
    expect(sameQuery('created:"today"')).not.toBe(sameQuery('added:"today"'));
  });
});

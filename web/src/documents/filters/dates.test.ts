import { describe, expect, it } from 'vitest';
import { type Filters, filtersFrom, withFilters } from '../list-address.ts';
import { chooseDays, choosePeriod, type FilterChange, hasPeriod, readDate, removeDates } from './dates.ts';

const from = (address: string): Filters => filtersFrom(new URLSearchParams(address));
/** The address after a change, with its signs readable. */
const changed = (address: string, change: (filters: Filters) => FilterChange) =>
  decodeURIComponent(
    withFilters(new URLSearchParams(address), ...change(from(address)))
      .toString()
      .replaceAll('+', ' '),
  );

describe('the dates of an address', () => {
  it('have days, a period or both', () => {
    const address = 'created__date__gte=2026-02-01&created__date__lte=2026-02-28&query=rent,added:"today"';
    expect(readDate(from(address), 'created')).toEqual({
      choice: { period: undefined, from: '2026-02-01', to: '2026-02-28' },
      names: ['created__date__gte', 'created__date__lte'],
    });
    expect(readDate(from(address), 'added').choice).toEqual({ period: 'today' });
    const both = from('created__date__gte=2026-02-01&query=created:"this year"');
    expect(readDate(both, 'created').choice).toMatchObject({ period: 'this-year', from: '2026-02-01' });
    expect([hasPeriod(both), hasPeriod(from('created__date__gte=2026-02-01'))]).toEqual([true, false]);
  });

  it.each(['yesterday', '2026-02-31', '2026-2-1', '02/01/2026'])('leave out what is no day: %s', (value) => {
    expect(readDate(from(`created__date__gte=${value}`), 'created')).toEqual({ choice: {}, names: [] });
  });
});

describe('a choice', () => {
  const address = 'query=rent,created:"today",added:[-1 week to now]&tags__id__all=3&page=2';

  it('of days takes the period of the same date away, and leaves the rest', () => {
    expect(changed(address, (filters) => chooseDays(filters, 'created', { from: '2026-02-01' }))).toBe(
      'tags__id__all=3&query=rent,added:[-1 week to now]&created__date__gte=2026-02-01',
    );
  });

  it('of a period takes the days of the same date away, and leaves the rest', () => {
    const days = 'created__date__gte=2026-02-01&created__date__lte=2026-02-28&added__date__gte=2026-03-01';
    expect(changed(days, (filters) => choosePeriod(filters, 'created', 'previous-month'))).toBe(
      'added__date__gte=2026-03-01&query=created:"previous month"',
    );
  });

  it('of nothing takes away only what the menu shows', () => {
    expect(changed(address, removeDates)).toBe('tags__id__all=3&query=rent');
    expect(changed('created__date__gte=tomorrow&added__date__lte=2026-02-01', removeDates)).toBe(
      'created__date__gte=tomorrow',
    );
    expect(changed('query=created:"today"', (filters) => choosePeriod(filters, 'created', undefined))).toBe(
      '',
    );
  });
});

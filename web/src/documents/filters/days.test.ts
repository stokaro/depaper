import { afterEach, describe, expect, it, vi } from 'vitest';
import { daysFor, daysOf } from './days.ts';

afterEach(() => vi.useRealTimers());

describe('the days of a period', () => {
  it.each([
    ['last-week', '2026-12-19', '2026-12-26'],
    ['last-month', '2026-11-26', '2026-12-26'],
    ['last-quarter', '2026-09-26', '2026-12-26'],
    ['last-year', '2025-12-26', '2026-12-26'],
    ['today', '2026-12-26', '2026-12-26'],
    ['yesterday', '2026-12-25', '2026-12-25'],
    ['this-month', '2026-12-01', '2026-12-31'],
    ['this-year', '2026-01-01', '2026-12-31'],
    ['previous-week', '2026-12-14', '2026-12-20'],
    ['previous-month', '2026-11-01', '2026-11-30'],
    ['previous-quarter', '2026-07-01', '2026-09-30'],
    ['previous-year', '2025-01-01', '2025-12-31'],
  ] as const)('%s on a Saturday in December', (period, from, to) => {
    expect(daysOf(period, '2026-12-26')).toEqual({ from, to });
  });

  it('begin on Monday for a week, also on a Sunday and on a Monday', () => {
    expect(daysOf('previous-week', '2026-12-27')).toEqual({ from: '2026-12-14', to: '2026-12-20' });
    expect(daysOf('previous-week', '2026-12-28')).toEqual({ from: '2026-12-21', to: '2026-12-27' });
  });

  it('end with the month when the other one is shorter', () => {
    expect(daysOf('last-month', '2027-03-31')).toEqual({ from: '2027-02-28', to: '2027-03-31' });
    expect(daysOf('last-year', '2028-02-29')).toEqual({ from: '2027-02-28', to: '2028-02-29' });
    expect(daysOf('previous-quarter', '2027-01-31')).toEqual({ from: '2026-10-01', to: '2026-12-31' });
  });

  it('begin at this time of the day for the import, in the zone of the server', () => {
    vi.useFakeTimers({ now: Date.parse('2026-12-26T20:15:00Z') });
    const { since, ...days } = daysFor('added', 'last-week', '2026-12-27', 'Asia/Kolkata');
    expect(days).toEqual({ from: '2026-12-20', to: '2026-12-27' });
    expect(since?.toAbsoluteString()).toBe('2026-12-19T20:15:00.000Z');
    expect(daysFor('created', 'last-week', '2026-12-27', 'Asia/Kolkata').since).toBeUndefined();
    expect(daysFor('added', 'this-month', '2026-12-27', 'Asia/Kolkata').since).toBeUndefined();
  });

  // The values come from a server whose clock was set to these moments.
  it.each([
    ['Europe/Berlin', '2026-03-29T11:00:00Z', '2026-03-22T12:00:00.000Z'],
    ['Europe/Berlin', '2026-10-26T10:00:00Z', '2026-10-19T09:00:00.000Z'],
    ['Australia/Lord_Howe', '2026-10-05T03:00:00Z', '2026-09-28T03:30:00.000Z'],
  ])('begin at the same time on the clock, also when it was changed since: %s, %s', (zone, now, since) => {
    vi.useFakeTimers({ now: Date.parse(now) });
    expect(daysFor('added', 'last-week', now.slice(0, 10), zone).since?.toAbsoluteString()).toBe(since);
  });
});

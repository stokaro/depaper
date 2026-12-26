/** The days that a period means now. The server counts them in the same way, see `dates.rs` in `crates/search`. */

import {
  type CalendarDate,
  type DateDuration,
  getLocalTimeZone,
  now,
  parseDate,
  type ZonedDateTime,
} from '@internationalized/date';
import type { DateName, PeriodName } from './query.ts';

export interface Days {
  from: string;
  /** This day too. */
  to: string;
  /**
   * The time of the first day when the period begins. It is there for the time of import in a period that ends now:
   * these begin at the same time of the day as now, and not at midnight.
   */
  since?: ZonedDateTime;
}

const rolling: Partial<Record<PeriodName, DateDuration>> = {
  'last-week': { weeks: 1 },
  'last-month': { months: 1 },
  'last-quarter': { months: 3 },
  'last-year': { years: 1 },
};

/** The first day of the calendar period with this day. A week begins on Monday, whatever the language says. */
function firstOf(day: CalendarDate, unit: string): CalendarDate {
  switch (unit) {
    case 'week':
      return day.subtract({ days: (day.toDate('UTC').getUTCDay() + 6) % 7 });
    case 'month':
      return day.set({ day: 1 });
    case 'quarter':
      return day.set({ day: 1, month: day.month - ((day.month - 1) % 3) });
    default:
      return day.set({ day: 1, month: 1 });
  }
}

const lengths: Record<string, DateDuration> = {
  week: { weeks: 1 },
  month: { months: 1 },
  quarter: { months: 3 },
  year: { years: 1 },
};

/** `today` is the day of the server, as `YYYY-MM-DD`. */
export function daysOf(period: PeriodName, today: string): Days {
  const day = parseDate(today);
  const days = (from: CalendarDate, to: CalendarDate) => ({ from: from.toString(), to: to.toString() });
  const back = rolling[period];
  if (back) return days(day.subtract(back), day);
  if (period === 'today') return days(day, day);
  if (period === 'yesterday') return days(day.subtract({ days: 1 }), day.subtract({ days: 1 }));
  const [which, unit = 'year'] = period.split('-');
  const length = lengths[unit] as DateDuration;
  const current = firstOf(day, unit);
  const first = which === 'previous' ? current.subtract(length) : current;
  return days(first, first.add(length).subtract({ days: 1 }));
}

/** The same with the time at which the period begins, where it is not midnight. */
export function daysFor(date: DateName, period: PeriodName, today: string, zone = getLocalTimeZone()): Days {
  const back = rolling[period];
  const days = daysOf(period, today);
  return back && date === 'added' ? { ...days, since: now(zone).subtract(back) } : days;
}

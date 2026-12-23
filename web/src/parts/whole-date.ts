import { CalendarDate, parseDate } from '@internationalized/date';

/** A date can be a few years ahead, for example the end of a contract. */
const yearsAhead = 5;

/**
 * The year that these digits mean, or nothing while they can still mean several ones. Two digits mean the
 * nearest year that is not too far ahead. Four digits mean what they say, also for a very old document.
 */
export function yearOf(digits: string, thisYear: number): number | undefined {
  const year = Number(digits);
  if (year >= 100) return digits.length === 4 ? year : undefined;
  if (digits.length < 2) return undefined;
  const latest = thisYear + yearsAhead;
  return latest - ((latest - year) % 100);
}

export function hasDay(year: number, month: number, day: number): boolean {
  const first = new CalendarDate(year, month, 1);
  return day >= 1 && day <= first.calendar.getDaysInMonth(first);
}

/** A stored date. An empty text stands for a date that is not complete. */
export const readDate = (value: string): CalendarDate | null => (value ? parseDate(value) : null);

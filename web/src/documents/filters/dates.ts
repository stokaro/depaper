/** What the menu of the dates means, and how it stands in the address (#149). */

import type { Filters } from '../list-address.ts';
import type { Read } from './choices.ts';
import { type DateName, dateNames, type PeriodName, periodIn, withPeriod } from './query.ts';

/**
 * The conditions for one date. An address and an old view can have a period and days together, and the server
 * applies both. A click on one of them takes the other one away.
 */
export interface DateChoice {
  period?: PeriodName | undefined;
  from?: string | undefined;
  /** This day too. */
  to?: string | undefined;
}

/** The parameters to take out of the address, and the ones to put in. */
export type FilterChange = [removed: string[], set: Filters];

const fromName = (date: DateName) => `${date}__date__gte`;
const toName = (date: DateName) => `${date}__date__lte`;

/** Anything else in the address is no day for the menu. The page then shows it as it is. */
function dayFrom(value = ''): string | undefined {
  if (!/^\d{4}-\d\d-\d\d$/.test(value)) return undefined;
  const time = Date.parse(`${value}T00:00:00Z`);
  // Some browsers make March out of February 31.
  return Number.isNaN(time) || !new Date(time).toISOString().startsWith(value) ? undefined : value;
}

const present = (filters: Filters, names: string[]) => names.filter((name) => name in filters);

export function readDate(filters: Filters, date: DateName): Read<DateChoice> {
  const [from, to] = [dayFrom(filters[fromName(date)]), dayFrom(filters[toName(date)])];
  return {
    choice: { period: periodIn(filters.query, date), from, to },
    names: [...(from ? [fromName(date)] : []), ...(to ? [toName(date)] : [])],
  };
}

export const isActive = ({ period, from, to }: DateChoice): boolean =>
  period !== undefined || from !== undefined || to !== undefined;

const withQuery = (query: string): Filters => (query ? { query } : {});

/** Another period for this date, or none. The days of the same date go away, and the other date stays. */
export const choosePeriod = (
  filters: Filters,
  date: DateName,
  period: PeriodName | undefined,
): FilterChange => [
  present(filters, ['query', fromName(date), toName(date)]),
  withQuery(withPeriod(filters.query, date, period)),
];

/** Other days for this date. Its period goes away. */
export const chooseDays = (
  filters: Filters,
  date: DateName,
  { from, to }: Pick<DateChoice, 'from' | 'to'>,
): FilterChange => [
  present(filters, ['query', fromName(date), toName(date)]),
  {
    ...withQuery(withPeriod(filters.query, date, undefined)),
    ...(from && { [fromName(date)]: from }),
    ...(to && { [toName(date)]: to }),
  },
];

export const removeDates = (filters: Filters): FilterChange => [
  ['query', ...dateNames.flatMap((date) => readDate(filters, date).names)],
  withQuery(dateNames.reduce((query, date) => withPeriod(query, date, undefined), filters.query ?? '')),
];

/** The periods of the list. Their days change at midnight, and the documents with them. */
export const hasPeriod = (filters: Filters): boolean =>
  dateNames.some((date) => periodIn(filters.query, date) !== undefined);

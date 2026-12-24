import { CalendarDate } from '@internationalized/date';
import type { DateForm } from './languages.ts';

/** A complete date, or what is wrong with it, or nothing yet. */
export interface TypedDate {
  /** YYYY-MM-DD */
  date?: string;
  /** A day that the month does not have. */
  noDay?: number;
  /** The year is outside of the limits. */
  isStrangeYear?: true;
}

export interface Years {
  first: number;
  last: number;
}

/** Another year is a mistake, or a year of another calendar: Persians and Arabs write 1402 and 1445 for 2024. */
export const years: Years = { first: 1500, last: 2999 };

/** For a date that can mean "no end", for example 31.12.9999. */
export const allYears: Years = { first: 1500, last: 9999 };

/** A year with two digits means the nearest one: at most this many years ahead, and otherwise in the past. */
const yearsAhead = 49;

function yearOf(digits: string, thisYear: number): number | undefined {
  const year = Number(digits);
  if (digits.length === 4) return year;
  if (digits.length !== 2) return undefined;
  const latest = thisYear + yearsAhead;
  return latest - ((latest - year) % 100);
}

/** The digits of Arabic and Persian as the ones that the server knows. */
export const plainDigits = (text: string) =>
  text.replace(/[\u0660-\u0669\u06f0-\u06f9]/g, (digit) => String(digit.charCodeAt(0) & 0xf));

/** What the parts of a date mean. */
interface Reading {
  form: DateForm;
  thisYear: number;
  limits: Years;
}

function check(year: string, month: string, day: string, { thisYear, limits }: Reading): TypedDate {
  const [wholeYear, monthNumber, dayNumber] = [yearOf(year, thisYear), Number(month), Number(day)];
  if (wholeYear === undefined || monthNumber < 1 || monthNumber > 12 || dayNumber < 1 || dayNumber > 31)
    return {};
  if (wholeYear < limits.first || wholeYear > limits.last) return { isStrangeYear: true };
  const first = new CalendarDate(wholeYear, monthNumber, 1);
  if (dayNumber > first.calendar.getDaysInMonth(first)) return { noDay: dayNumber };
  return { date: first.set({ day: dayNumber }).toString() };
}

/** Three parts in the order of the form. */
function inOrder(parts: string[], reading: Reading): TypedDate {
  const part = (name: 'y' | 'm' | 'd') => parts[reading.form.indexOf(name)] ?? '';
  return check(part('y'), part('m'), part('d'), reading);
}

/** Digits without a sign between them: day and month of this year, or a short or a whole year with them. */
function fromDigits(digits: string, reading: Reading): TypedDate {
  const lengths: Record<number, number> = { 4: 0, 6: 2, 8: 4 };
  const yearLength = lengths[digits.length];
  if (yearLength === undefined) return {};
  let rest = digits;
  const parts = [...reading.form.slice(0, 3)].map((name) => {
    const length = name === 'y' ? yearLength : 2;
    const part = rest.slice(0, length);
    rest = rest.slice(length);
    return part || String(reading.thisYear);
  });
  return inOrder(parts, reading);
}

/** Reads what a user types. Year, month, day in this order counts in every language. */
export function readTyped(typed: string, form: DateForm, thisYear: number, limits = years): TypedDate {
  const reading = { form, thisYear, limits };
  const text = plainDigits(typed.trim())
    .replace(/\.\s+/g, '.')
    .replace(/(\d)\.$/, '$1');
  if (/^\d+$/.test(text)) {
    const found = fromDigits(text, reading);
    if (found.date || found.noDay || text.length !== 8) return found;
    // In Germany, 20121103 would be the twentieth of December 1103. It means the third of November 2012.
    const other = fromDigits(text, { ...reading, form: 'ymd-' });
    return other.date || other.noDay ? other : found;
  }
  const [, first = '', sign, month = '', last = ''] =
    /^(\d{1,4})([.,/-])(\d{1,2})[.,/-](\d{1,4})$/.exec(text) ?? [];
  if (!sign) return {};
  if (first.length === 4) return check(first, month, last, reading);
  // Where the year comes first, 09/03/24 is the ninth of March for many people. Only 09-03-24 is clear.
  if (form.startsWith('y') && sign !== form.slice(3)) return {};
  return inOrder([first, month, last], reading);
}

/** Writes YYYY-MM-DD in the form that the user types. */
export function writeDate(date: string, form: DateForm): string {
  const [y = '', m = '', d = ''] = date.split('-');
  const parts: Record<string, string> = { y, m, d };
  return [...form.slice(0, 3)].map((name) => parts[name]).join(form.slice(3));
}

import { CalendarDate } from '@internationalized/date';
import type { DateForm } from './languages.ts';

/** A complete date, or a day that the month does not have, or nothing yet. */
export interface TypedDate {
  /** YYYY-MM-DD */
  date?: string;
  noDay?: number;
}

/** A year with two digits means the nearest one: at most this many years ahead, and otherwise in the past. */
const yearsAhead = 49;

function yearOf(digits: string, thisYear: number): number | undefined {
  const year = Number(digits);
  if (digits.length === 4) return year >= 100 ? year : undefined;
  if (digits.length !== 2) return undefined;
  const latest = thisYear + yearsAhead;
  return latest - ((latest - year) % 100);
}

/** The digits of Arabic and Persian as the ones that the server knows. */
const plainDigits = (text: string) =>
  text.replace(/[\u0660-\u0669\u06f0-\u06f9]/g, (digit) => String(digit.charCodeAt(0) & 0xf));

function check(year: string, month: string, day: string, thisYear: number): TypedDate {
  const [wholeYear, monthNumber, dayNumber] = [yearOf(year, thisYear), Number(month), Number(day)];
  if (wholeYear === undefined || monthNumber < 1 || monthNumber > 12 || dayNumber < 1) return {};
  const first = new CalendarDate(wholeYear, monthNumber, 1);
  if (dayNumber > first.calendar.getDaysInMonth(first)) return dayNumber <= 31 ? { noDay: dayNumber } : {};
  return { date: first.set({ day: dayNumber }).toString() };
}

/** Three parts in the order of the form. */
function inOrder(parts: string[], form: DateForm, thisYear: number): TypedDate {
  const part = (name: 'y' | 'm' | 'd') => parts[form.indexOf(name)] ?? '';
  return check(part('y'), part('m'), part('d'), thisYear);
}

/** Digits without a sign between them: day and month of this year, or a short or a whole year with them. */
function fromDigits(digits: string, form: DateForm, thisYear: number): TypedDate {
  const lengths: Record<number, number> = { 4: 0, 6: 2, 8: 4 };
  const yearLength = lengths[digits.length];
  if (yearLength === undefined) return {};
  let rest = digits;
  const parts = [...form.slice(0, 3)].map((name) => {
    const length = name === 'y' ? yearLength : 2;
    const part = rest.slice(0, length);
    rest = rest.slice(length);
    return part || String(thisYear);
  });
  return inOrder(parts, form, thisYear);
}

/** Reads what a user types. Year, month, day in this order counts in every language. */
export function readTyped(typed: string, form: DateForm, thisYear: number): TypedDate {
  const text = plainDigits(typed.trim())
    .replace(/\.\s+/g, '.')
    .replace(/(\d)\.$/, '$1');
  if (/^\d+$/.test(text)) {
    const found = fromDigits(text, form, thisYear);
    if (found.date || found.noDay || text.length !== 8) return found;
    return fromDigits(text, 'ymd-', thisYear);
  }
  const parts = /^(\d{1,4})[.,/-](\d{1,2})[.,/-](\d{1,4})$/.exec(text)?.slice(1);
  if (!parts) return {};
  return inOrder(parts, parts[0]?.length === 4 ? 'ymd-' : form, thisYear);
}

/** Writes YYYY-MM-DD in the form that the user types. */
export function writeDate(date: string, form: DateForm): string {
  const [y = '', m = '', d = ''] = date.split('-');
  const parts: Record<string, string> = { y, m, d };
  return [...form.slice(0, 3)].map((name) => parts[name]).join(form.slice(3));
}

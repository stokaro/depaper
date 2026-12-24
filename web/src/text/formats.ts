import type { Language } from './catalog.ts';
import { type DateForm, dateFormOf, intlCodes, matchCode } from './languages.ts';
import type { Amount } from './money.ts';

type Length = 'short' | 'medium' | 'long';
type Moment = string | number;

/** How the user reads and types dates and numbers. The browser knows the names and the signs. */
export interface Formats {
  /** The date of a document. It has no time zone and never moves by a day. */
  day: (date: string) => string;
  /** A date with the name of its month, so that nobody can read it in two ways. */
  dayInWords: (date: string) => string;
  /** A point in time, in the time zone of the browser. */
  time: (time: Moment) => string;
  /** Only the day of a point in time. */
  dayOf: (time: Moment) => string;
  /** A month without a year, from 1 to 12. */
  month: (month: number) => string;
  /** The time since then in words, or nothing after a week. `When` shows it on a page. */
  ago: (time: Moment, now: number) => string | undefined;
  number: (value: number, options?: Intl.NumberFormatOptions) => string;
  /** An amount with its currency, exactly as it is stored. */
  money: (amount: Amount) => string;
  fileSize: (bytes: number) => string;
  /** The order and the signs of a typed date. */
  dateForm: DateForm;
  /** The codes of the date language, for a calendar. */
  dateLocales: string[];
}

const known = new Map<string, Intl.DateTimeFormat | Intl.NumberFormat>();

/** Creating a format is slow, and a list needs many of them. */
function kept<Format extends Intl.DateTimeFormat | Intl.NumberFormat>(
  key: string,
  create: () => Format,
): Format {
  const format = (known.get(key) as Format | undefined) ?? create();
  known.set(key, format);
  return format;
}

const dates = (codes: string[], options: Intl.DateTimeFormatOptions) =>
  kept(`date ${codes} ${JSON.stringify(options)}`, () => new Intl.DateTimeFormat(codes, options));
const numbers = (codes: string[], options: Intl.NumberFormatOptions = {}) =>
  kept(`number ${codes} ${JSON.stringify(options)}`, () => new Intl.NumberFormat(codes, options));

/** `iso-8601` is no language. Swedish writes its short dates in this form. */
const iso = 'iso-8601';

const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'] as const;
const decimals = [0, 0, 1, 1, 2, 2];

export function createFormats(language: Language, dateLanguage: string, length: Length): Formats {
  const isIso = dateLanguage === iso;
  const code = matchCode(dateLanguage, []) ?? language.code;
  const locales = isIso ? ['sv-SE'] : intlCodes(code);
  const dateLocales = isIso ? language.formats : locales;
  const dateStyle = isIso ? 'short' : length;
  const dayIn = (codes: string[], style: Length, date: string) =>
    dates(codes, { dateStyle: style, timeZone: 'UTC' }).format(new Date(`${date}T00:00:00Z`));
  const numberIn = (value: number, options?: Intl.NumberFormatOptions) =>
    numbers(language.formats, options).format(value);
  return {
    day: (date) => dayIn(locales, dateStyle, date),
    dayInWords: (date) => dayIn(dateLocales, 'long', date),
    time: (time) => dates(locales, { dateStyle, timeStyle: 'short' }).format(new Date(time)),
    dayOf: (time) => dates(locales, { dateStyle }).format(new Date(time)),
    month: (month) =>
      dates(dateLocales, { month: 'long', timeZone: 'UTC' }).format(Date.UTC(2000, month - 1)),
    ago: (time, now) => {
      const minutes = Math.floor((now - new Date(time).getTime()) / 60_000);
      // The clocks of the server and of the browser differ a little.
      if (minutes === 0 || minutes === -1) return language.text('just-now');
      const days = Math.floor(minutes / (24 * 60));
      if (minutes < 0 || days >= 7) return undefined;
      const words = new Intl.RelativeTimeFormat(language.locale, { numeric: 'auto' });
      if (minutes < 60) return words.format(-minutes, 'minute');
      if (days < 1) return words.format(-Math.floor(minutes / 60), 'hour');
      return words.format(-days, 'day');
    },
    number: numberIn,
    money: ({ currency, number }) => {
      // Some currencies have no decimals. The stored ones must not disappear in the display.
      const digits = number.endsWith('.00') ? {} : { minimumFractionDigits: 2 };
      const options: Intl.NumberFormatOptions = currency
        ? { style: 'currency', currency, ...digits, maximumFractionDigits: 2 }
        : { minimumFractionDigits: 2, maximumFractionDigits: 2 };
      // As a text, a long amount keeps all its digits.
      return numbers(language.formats, options).format(number as Intl.StringNumericLiteral);
    },
    fileSize: (bytes) => {
      let step = 0;
      let size = bytes;
      const shown = () => Number(size.toFixed(decimals[step]));
      while (shown() >= 1024 && step < units.length - 1) {
        size /= 1024;
        step += 1;
      }
      const digits = decimals[step] ?? 0;
      const number = numberIn(size, { minimumFractionDigits: digits, maximumFractionDigits: digits });
      return language.text('file-size', { size: number, unit: units[step] ?? 'B' });
    },
    dateForm: isIso ? 'ymd-' : dateFormOf(code),
    dateLocales,
  };
}

import { usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';

const styles = { shortDate: 'short', mediumDate: 'medium', longDate: 'long' } as const;

/** `iso-8601` is no language. Swedish writes its short dates in this form. */
const localeOf = (stored: string, language: string): string => {
  if (stored === 'iso-8601') return 'sv-SE';
  try {
    return Intl.getCanonicalLocales(stored)[0] ?? language;
  } catch {
    return language;
  }
};

const formats = new Map<string, Intl.DateTimeFormat>();

/** Creating a format is slow, and a list needs many of them. */
function format(locale: string, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  const key = `${locale} ${JSON.stringify(options)}`;
  const known = formats.get(key) ?? new Intl.DateTimeFormat(locale, options);
  formats.set(key, known);
  return known;
}

export interface Dates {
  /** The date of a document. It has no time zone and never moves by a day. */
  day: (date: string) => string;
  /** A point in time, in the time zone of the browser. */
  time: (time: string) => string;
  /** Only the day of a point in time. */
  dayOf: (time: string) => string;
}

/** Writes dates in the form that the user has chosen. */
export function useDates(): Dates {
  const { code } = useLanguage();
  const chosen = usePreference('date_display.date_locale');
  const length = usePreference('date_display.date_format');
  const locale = localeOf(chosen, code);
  const dateStyle = chosen === 'iso-8601' ? 'short' : styles[length];
  return {
    day: (date) => format(locale, { dateStyle, timeZone: 'UTC' }).format(new Date(`${date}T00:00:00Z`)),
    time: (time) => format(locale, { dateStyle, timeStyle: 'short' }).format(new Date(time)),
    dayOf: (time) => format(locale, { dateStyle }).format(new Date(time)),
  };
}

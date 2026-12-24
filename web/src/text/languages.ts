/**
 * The languages that a stored preference can name, also those without a translation. The codes are a part of
 * the contract with existing installations. They are in lower case, for example `de-de`.
 */

/** How a date is typed: the order of year, month and day, and the sign between them. */
export type DateForm = 'mdy/' | 'dmy/' | 'dmy.' | 'dmy-' | 'ymd-' | 'ymd/' | 'ymd.';

const forms: Record<DateForm, string> = {
  'mdy/': 'en-us',
  'dmy/': 'ca-es el-gr en-gb es-es fr-fr it-it pt-br pt-pt vi-vn',
  'dmy.': 'be-by bg-bg cs-cz da-dk de-de fi-fi hr-hr lb-lu no-no pl-pl ro-ro ru-ru sk-sk sl-si sr-cs uk-ua',
  'dmy-': 'id-id nl-nl',
  'ymd-': 'af-za ar-ar fa-ir ko-kr sv-se tr-tr zh-cn',
  'ymd/': 'ja-jp zh-tw',
  'ymd.': 'hu-hu',
};

const formOf = new Map<string, DateForm>(
  Object.entries(forms).flatMap(([form, codes]) =>
    codes.split(' ').map((code) => [code, form as DateForm] as const),
  ),
);

export const languageCodes: readonly string[] = [...formOf.keys()].sort();

export const isKnown = (code: string): boolean => formOf.has(code);

/** A language that is not in the list has the form that everybody reads in the same way. */
export const dateFormOf = (code: string): DateForm => formOf.get(code) ?? 'ymd-';

const languagePart = (code: string) => code.split('-', 1)[0] ?? code;

/** Languages with two regions in the list. Without one, the first counts. */
const regions: Record<string, readonly string[]> = {
  en: ['en-us', 'en-gb'],
  pt: ['pt-br', 'pt-pt'],
  zh: ['zh-cn', 'zh-tw'],
};

const monthIsFirst = (code: string) => new Intl.DateTimeFormat(code).formatToParts(0)[0]?.type === 'month';

/** Finds the language for a code of a browser or of a user: with its region first, then without. */
export function matchCode(wanted: string, catalogs: readonly string[]): string | undefined {
  let locale: Intl.Locale;
  try {
    locale = new Intl.Locale(wanted);
  } catch {
    return undefined;
  }
  const known = [...languageCodes, ...catalogs.map((name) => name.toLowerCase())];
  const exact = [wanted.toLowerCase(), `${locale.language}-${locale.region?.toLowerCase()}`];
  const found = exact.find((code) => isKnown(code) || (code.includes('-') && known.includes(code)));
  if (found) return found;
  const language = ['nb', 'nn'].includes(locale.language) ? 'no' : locale.language;
  // Few regions read 03/04 as the fourth of March. Some write the year first, and the day comes first there too
  // when somebody types a date with this sign.
  if (language === 'en' && locale.region) return monthIsFirst(wanted) ? 'en-us' : 'en-gb';
  if (language === 'zh') return locale.maximize().script === 'Hant' ? 'zh-tw' : 'zh-cn';
  return (
    regions[language]?.[0] ??
    languageCodes.find((code) => languagePart(code) === language) ??
    known.find((code) => code === language)
  );
}

/** The catalog with the texts for a language. One for a region never serves another region. */
export function catalogFor(code: string, catalogs: readonly string[]): string | undefined {
  const find = (wanted: string) => catalogs.find((name) => name.toLowerCase() === wanted);
  return find(code) ?? find(languagePart(code));
}

export interface Wishes {
  /** The stored preference. It is empty for "language of the browser". */
  chosen: string;
  /** The language of the sign-in page. */
  cookie: string | undefined;
  browser: readonly string[];
}

export interface LanguageChoice {
  /** Dates and numbers follow this language, also without a translation. */
  code: string;
  /** The language of the texts. */
  spoken: string;
}

/**
 * The language of the interface. The browser names several languages in the order of the user. The texts have
 * the first one that Depaper can speak, and dates never go on to it: 03/04 means another day there.
 */
export function chooseLanguage(
  { chosen, cookie, browser }: Wishes,
  catalogs: readonly string[],
): LanguageChoice {
  const own = [chosen, cookie].map((code) => code && matchCode(code, catalogs)).find((code) => !!code);
  const wanted = own ? [own] : browser.flatMap((code) => matchCode(code, catalogs) ?? []);
  return {
    code: wanted[0] ?? 'en-us',
    spoken: wanted.find((code) => catalogFor(code, catalogs)) ?? 'en-us',
  };
}

/** The code that browsers and screen readers know. `ar-ar` would be the Arabic of Argentina. */
export function standardCode(code: string): string {
  const other: Record<string, string> = { 'ar-ar': 'ar', 'no-no': 'nb-NO' };
  return other[code] ?? Intl.getCanonicalLocales(code)[0] ?? code;
}

/**
 * The codes for the functions of the browser. Without a second one, a browser that does not know a language
 * takes its own, and the user sees dates in a third language. Documents always have the Gregorian calendar.
 */
export function intlCodes(code: string): string[] {
  const own = code === 'fa-ir' ? 'fa-IR-u-ca-gregory' : standardCode(code);
  return [own, ...(code === 'lb-lu' ? ['de-LU'] : []), 'en-GB'];
}

/** The name of a language in itself, or in another language. It comes from the browser. */
export function nameOf(code: string, inLanguage?: string): string {
  const language = languagePart(code);
  const shown = regions[language] ? standardCode(code) : language;
  const names = new Intl.DisplayNames(inLanguage ? [inLanguage] : [shown, 'en'], { type: 'language' });
  const name = names.of(shown) ?? code;
  return name.charAt(0).toLocaleUpperCase(shown) + name.slice(1);
}

import { useState } from 'react';
import { SelectField } from '../parts/select-field.tsx';
import type { Language } from '../text/catalog.ts';
import { createFormats } from '../text/formats.ts';
import { useLanguage } from '../text/language.tsx';
import { catalogFor, chooseLanguage, languageCodes, matchCode, nameOf } from '../text/languages.ts';
import { catalogs, percentOf } from '../text/load.ts';
import { useFormats } from '../text/use-formats.ts';
import type { PreferenceValue } from './table.ts';

/** From here on, a language is a normal choice. Below, it is marked as incomplete. */
const completeFrom = 95;

/** RAC has no empty key. */
const none = 'none';

const lengths = { shortDate: 'short', mediumDate: 'medium', longDate: 'long' } as const;

export interface LanguageValues {
  language: string;
  'date_display.date_locale': string;
  'date_display.date_format': PreferenceValue<'date_display.date_format'>;
}

function useLanguageGroups(stored: string) {
  const { text, locale, formats } = useLanguage();
  const { number } = useFormats();
  const isEnglish = locale.startsWith('en');
  const nameIn = (code: string) => {
    const [own, english] = [nameOf(code), nameOf(code, 'en')];
    return isEnglish || own === english ? own : text('language-name', { own, english });
  };
  const all = new Set([
    ...languageCodes,
    ...catalogs.filter((name) => name.includes('-')).map((name) => name.toLowerCase()),
  ]);
  // Somebody can have stored a code that nobody knows. It stays until the user chooses another one.
  if (stored) all.add(stored);
  const { compare } = new Intl.Collator(formats);
  const options = [...all]
    .map((code) => {
      const catalog = catalogFor(code, catalogs);
      const percent = catalog === undefined ? 0 : percentOf(catalog);
      return { id: code, label: matchCode(code, catalogs) ? nameIn(code) : code, percent };
    })
    .sort((one, other) => compare(one.label, other.label));
  const browser = chooseLanguage({ chosen: '', cookie: undefined, browser: navigator.languages }, catalogs);
  const first = { id: none, label: text('language-of-browser', { language: nameIn(browser) }) };
  const groups = [
    {
      title: text('languages-translated'),
      options: [first, ...options.filter(({ percent }) => percent >= completeFrom)],
    },
    {
      title: text('languages-incomplete'),
      options: options
        .filter(({ percent }) => percent > 0 && percent < completeFrom)
        .map((option) => ({
          ...option,
          note: text('language-percent', { percent: number(option.percent / 100, { style: 'percent' }) }),
        })),
    },
    { title: text('languages-missing'), options: options.filter(({ percent }) => percent === 0) },
  ];
  return { groups: groups.filter((group) => group.options.length > 0), options };
}

/** The language of the texts, and the form of the dates. The dates can follow another language. */
export function LanguageFields({
  values,
  onChange,
}: {
  values: LanguageValues;
  onChange: (changes: Partial<LanguageValues>) => void;
}) {
  const language = useLanguage();
  const { text } = language;
  const stored = matchCode(values.language, catalogs) ?? values.language;
  const { groups, options } = useLanguageGroups(stored);
  const [now] = useState(() => new Date());
  const today = [now.getFullYear(), now.getMonth() + 1, now.getDate()]
    .map((part) => String(part).padStart(2, '0'))
    .join('-');
  const dateLanguage = values['date_display.date_locale'];
  const length = values['date_display.date_format'];
  const example = (inLanguage: string, inLength = length, of: Language = language) =>
    createFormats(of, inLanguage, lengths[inLength]).day(today);
  const isMissing = options.some(({ id, percent }) => id === stored && percent === 0);
  return (
    <>
      <SelectField
        label={text('language')}
        value={stored || none}
        onChange={(code) => onChange({ language: code === none ? '' : code })}
        groups={groups}
        hint={isMissing ? text('language-missing-hint') : undefined}
      />
      <SelectField
        label={text('date-language')}
        value={(matchCode(dateLanguage, []) ?? dateLanguage) || none}
        onChange={(code) => onChange({ 'date_display.date_locale': code === none ? '' : code })}
        groups={[
          {
            title: text('date-language'),
            options: [
              { id: none, label: text('date-language-same'), note: example('') },
              { id: 'iso-8601', label: text('date-language-iso'), note: example('iso-8601') },
            ],
          },
          {
            title: text('date-languages'),
            options: options
              .filter(({ id }) => languageCodes.includes(id))
              .map(({ id, label }) => ({ id, label, note: example(id) })),
          },
        ]}
      />
      <SelectField
        label={text('date-length')}
        value={length}
        onChange={(next) => onChange({ 'date_display.date_format': next })}
        groups={[
          {
            title: text('date-length'),
            options: [
              { id: 'shortDate', label: text('date-short'), note: example(dateLanguage, 'shortDate') },
              { id: 'mediumDate', label: text('date-medium'), note: example(dateLanguage, 'mediumDate') },
              { id: 'longDate', label: text('date-long'), note: example(dateLanguage, 'longDate') },
            ],
          },
        ]}
      />
    </>
  );
}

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

const withoutChoice = () => ({ chosen: '', cookie: undefined, browser: navigator.languages });

/** Another user of this browser can have left a language behind. It is no choice of this user. */
export const hasOtherLanguage = (stored: string, shown: string): boolean =>
  !stored && shown !== chooseLanguage(withoutChoice(), catalogs).code;

function useLanguageGroups(stored: string) {
  const { text, locale, formats, code: language } = useLanguage();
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
  const { code } = chooseLanguage(withoutChoice(), catalogs);
  const { spoken } = chooseLanguage({ ...withoutChoice(), chosen: stored }, catalogs);
  const first = { id: none, label: text('language-of-browser', { language: nameIn(code) }) };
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
  const isLeftBehind = hasOtherLanguage(stored, language);
  const isMissing = !isLeftBehind && catalogFor(stored || code, catalogs) === undefined;
  return {
    groups: groups.filter((group) => group.options.length > 0),
    options,
    leftBehind: isLeftBehind ? nameIn(language) : undefined,
    /** The language of the texts, if Depaper has none in the wanted language. */
    instead: isMissing ? nameIn(spoken) : undefined,
  };
}

/** The language of the texts, and the form of the dates. The dates can follow another language. */
export function LanguageFields({
  values,
  onChange,
  isReadOnly = false,
}: {
  values: LanguageValues;
  onChange: (changes: Partial<LanguageValues>) => void;
  isReadOnly?: boolean;
}) {
  const language = useLanguage();
  const { text } = language;
  const formats = useFormats();
  const stored = matchCode(values.language, catalogs) ?? values.language;
  const { groups, options, leftBehind, instead } = useLanguageGroups(stored);
  const [now] = useState(() => new Date());
  const today = [now.getFullYear(), now.getMonth() + 1, now.getDate()]
    .map((part) => String(part).padStart(2, '0'))
    .join('-');
  const dateLanguage = values['date_display.date_locale'];
  const length = values['date_display.date_format'];
  const example = (inLanguage: string, inLength = length, of: Language = language) =>
    createFormats(of, inLanguage, lengths[inLength]).day(today);
  return (
    <>
      <SelectField
        label={text('language')}
        value={leftBehind ? undefined : stored || none}
        instead={leftBehind}
        onChange={(code) => onChange({ language: code === none ? '' : code })}
        groups={groups}
        hint={instead && text('language-missing-hint', { language: instead })}
        isReadOnly={isReadOnly}
      />
      <SelectField
        label={text('date-language')}
        value={(matchCode(dateLanguage, []) ?? dateLanguage) || none}
        onChange={(code) => onChange({ 'date_display.date_locale': code === none ? '' : code })}
        isReadOnly={isReadOnly}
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
        isReadOnly={isReadOnly}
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
      <p>
        {text('format-examples', {
          date: formats.dayOf(now.getTime()),
          time: formats.time(now.getTime()),
          number: formats.number(12345.6),
          size: formats.fileSize(1024 ** 2 * 1.5),
        })}
      </p>
    </>
  );
}

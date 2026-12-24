import { useMemo } from 'react';
import { usePreference } from '../start/app.tsx';
import { createFormats, type Formats } from './formats.ts';
import { useLanguage } from './language.tsx';

const lengths = { shortDate: 'short', mediumDate: 'medium', longDate: 'long' } as const;

/** Writes dates, times and numbers in the form that the user has chosen. */
export function useFormats(): Formats {
  const language = useLanguage();
  const dateLanguage = usePreference('date_display.date_locale');
  const length = lengths[usePreference('date_display.date_format')];
  return useMemo(() => createFormats(language, dateLanguage, length), [language, dateLanguage, length]);
}

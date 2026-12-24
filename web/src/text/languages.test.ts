import { describe, expect, it } from 'vitest';
import {
  catalogFor,
  chooseLanguage,
  dateFormOf,
  intlCodes,
  isKnown,
  languageCodes,
  matchCode,
  nameOf,
} from './languages.ts';

const catalogs = ['en', 'de'];

describe('a wanted code', () => {
  it.each([
    ['de-AT', 'de-de'],
    ['DE', 'de-de'],
    ['de-Latn-DE-1996', 'de-de'],
    ['pt', 'pt-br'],
    ['pt-PT', 'pt-pt'],
    ['pt-AO', 'pt-br'],
    ['no', 'no-no'],
    ['nb', 'no-no'],
    ['nn-NO', 'no-no'],
    ['zh', 'zh-cn'],
    ['zh-Hans-SG', 'zh-cn'],
    ['zh-HK', 'zh-tw'],
    ['zh-Hant', 'zh-tw'],
    ['ar-EG', 'ar-ar'],
    ['sr-Latn-RS', 'sr-cs'],
    ['en', 'en-us'],
    ['en-GB', 'en-gb'],
    ['en-PH', 'en-us'],
  ])('%s leads to %s', (wanted, code) => {
    expect(matchCode(wanted, catalogs)).toBe(code);
  });

  it('of an English region leads to the American form only where the month comes first', () => {
    // The last four write the year first. Nobody there reads 03/04 as the fourth of March.
    for (const code of ['en-AU', 'en-IE', 'en-IN', 'en-ZA', 'en-CA', 'en-SE', 'en-JP'])
      expect(matchCode(code, catalogs), code).toBe('en-gb');
  });

  it('that nobody knows counts as missing', () => {
    for (const wanted of ['xx-yy', 'not a language', '<b>', '', 'iso-8601'])
      expect(matchCode(wanted, catalogs)).toBeUndefined();
  });

  it('can be a language that only has a catalog', () => {
    expect(matchCode('eo', [...catalogs, 'eo'])).toBe('eo');
    expect(matchCode('ar-XB', [...catalogs, 'ar-XB'])).toBe('ar-xb');
  });
});

describe('the choice of the language', () => {
  const all = (chosen: string, cookie: string | undefined, browser: string[]) =>
    chooseLanguage({ chosen, cookie, browser }, catalogs);
  const choose = (...wishes: Parameters<typeof all>) => all(...wishes).code;

  it('takes the one of the user, then the cookie, then the browser, then English', () => {
    expect(choose('de-de', 'en-us', ['fr'])).toBe('de-de');
    expect(choose('', 'de-de', ['en-US'])).toBe('de-de');
    expect(choose('', undefined, ['de-AT', 'en'])).toBe('de-de');
    expect(choose('', undefined, [])).toBe('en-us');
  });

  it('keeps the wish of the user when it has no translation', () => {
    expect(all('vi-vn', 'de-de', ['de'])).toEqual({ code: 'vi-vn', spoken: 'en-us' });
  });

  it('goes on to the next language of the browser for the texts, and never for the dates', () => {
    expect(all('', undefined, ['vi-VN', 'de', 'en'])).toEqual({ code: 'vi-vn', spoken: 'de-de' });
    expect(all('', undefined, ['vi-VN', 'fi'])).toEqual({ code: 'vi-vn', spoken: 'en-us' });
    // The usual lists of browsers in these languages end with American English.
    for (const [first, code] of [
      ['fr-FR', 'fr-fr'],
      ['it-IT', 'it-it'],
      ['pl-PL', 'pl-pl'],
    ] as const) {
      const choice = all('', undefined, [first, first.slice(0, 2), 'en-US', 'en']);
      expect(choice).toEqual({ code, spoken: 'en-us' });
      expect(dateFormOf(choice.code)).toMatch(/^dmy/);
    }
  });

  it('goes over an unknown code', () => {
    expect(choose('xx-yy', undefined, ['en-US'])).toBe('en-us');
    expect(choose('xx-yy', '<b>', ['de'])).toBe('de-de');
  });
});

describe('a catalog', () => {
  it('serves its language, and a region first', () => {
    expect(catalogFor('de-de', catalogs)).toBe('de');
    expect(catalogFor('en-gb', catalogs)).toBe('en');
    expect(catalogFor('pt-br', ['en', 'pt-PT', 'pt-BR'])).toBe('pt-BR');
    expect(catalogFor('vi-vn', catalogs)).toBeUndefined();
  });

  it('for one region does not serve the other one', () => {
    expect(catalogFor('pt-br', ['en', 'pt-PT'])).toBeUndefined();
  });
});

describe('a known language', () => {
  it('is one of 38, and iso-8601 is only for dates', () => {
    expect(languageCodes).toHaveLength(38);
    expect(languageCodes).not.toContain('iso-8601');
    expect(isKnown('vi-vn')).toBe(true);
    expect(isKnown('xx-yy')).toBe(false);
  });

  it('has its own name, with a region only where there are two', () => {
    expect(nameOf('de-de')).toBe('Deutsch');
    expect(nameOf('fr-fr')).toBe('Français');
    expect(nameOf('ar-ar')).toBe('العربية');
    expect(nameOf('pt-br')).toBe('Português (Brasil)');
    expect(nameOf('de-de', 'en')).toBe('German');
  });

  it('never leaves the choice to the browser, and always has the calendar of the documents', () => {
    for (const code of languageCodes) {
      const { locale, calendar } = new Intl.DateTimeFormat(intlCodes(code)).resolvedOptions();
      expect(calendar, code).toBe('gregory');
      expect(locale, code).toMatch(/^[a-z]{2}/);
    }
    // Chrome does not know these two.
    expect(intlCodes('lb-lu')).toEqual(['lb-LU', 'de-LU', 'en-GB']);
    expect(intlCodes('be-by')).toEqual(['be-BY', 'en-GB']);
  });
});

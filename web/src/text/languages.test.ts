import { describe, expect, it } from 'vitest';
import {
  catalogFor,
  chooseLanguage,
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
  ])('%s leads to %s', (wanted, code) => {
    expect(matchCode(wanted, catalogs)).toBe(code);
  });

  it('of an English region leads to the English that writes its dates in the same order', () => {
    expect(['en-AU', 'en-IE', 'en-IN'].map((code) => matchCode(code, catalogs))).toEqual(
      Array(3).fill('en-gb'),
    );
    expect(['en-PH', 'en-CA'].map((code) => matchCode(code, catalogs))).toEqual(Array(2).fill('en-us'));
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
  const choose = (chosen: string, cookie: string | undefined, browser: string[], names = catalogs) =>
    chooseLanguage({ chosen, cookie, browser }, names);

  it('takes the one of the user, then the cookie, then the browser, then English', () => {
    expect(choose('de-de', 'en-us', ['fr'])).toBe('de-de');
    expect(choose('', 'de-de', ['en-US'])).toBe('de-de');
    expect(choose('', undefined, ['de-AT', 'en'])).toBe('de-de');
    expect(choose('', undefined, [])).toBe('en-us');
  });

  it('keeps the wish of the user when it has no translation', () => {
    expect(choose('vi-vn', 'de-de', ['de'])).toBe('vi-vn');
  });

  it('goes on to the next language of the browser when one has no translation', () => {
    expect(choose('', undefined, ['vi-VN', 'de', 'en'])).toBe('de-de');
    expect(choose('', undefined, ['vi-VN', 'fi'])).toBe('vi-vn');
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

import { describe, expect, it } from 'vitest';
import { readCatalog } from './catalog.ts';
import { compareCatalogs, textsInCode } from './check-texts.ts';

const english = readCatalog('remove = Remove { $name }\nsave = Save', 'en');

describe('the check of the texts', () => {
  it('finds a placeholder that is missing in a translation', () => {
    expect(compareCatalogs(english, readCatalog('remove = Entfernen', 'de'))).toEqual([
      'remove has the placeholders none, but English has name',
    ]);
  });

  it('finds a text that English does not have, and accepts a missing translation', () => {
    expect(compareCatalogs(english, readCatalog('sichern = Sichern', 'de'))).toEqual([
      'sichern does not exist in English',
    ]);
  });

  it('finds a text in an attribute of the code', () => {
    expect(textsInCode('<Button aria-label="Close" className="wide" title={text(\'save\')} />')).toEqual([
      'aria-label="Close"',
    ]);
  });

  it('refuses a catalog with a syntax error', () => {
    expect(() => readCatalog('remove = { $name', 'de.ftl')).toThrow('de.ftl: this is not valid Fluent');
  });
});

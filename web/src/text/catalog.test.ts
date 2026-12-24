import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { createTestLanguages } from '../../dev/test-languages.ts';
import { createLanguage } from './catalog.ts';

const catalog = (name: string) => readFileSync(new URL(`../../locales/${name}.ftl`, import.meta.url), 'utf8');

/** Fluent puts invisible marks around inserted values, so that writing directions do not mix. */
const plain = (text: string) => text.replace(/[\u2066-\u2069]/g, '');

describe('a text', () => {
  it('has the plural form and the number format of its language', () => {
    const english = createLanguage('en-us');
    const german = createLanguage('de-de', catalog('de'));
    expect(plain(english.text('document-count', { count: 1 }))).toBe('1 document');
    expect(plain(english.text('document-count', { count: 10000 }))).toBe('10,000 documents');
    expect(plain(german.text('document-count', { count: 10000 }))).toBe('10.000 Dokumente');
  });

  it('appears in English when the translation is missing, with the numbers of the language', () => {
    const german = createLanguage('de-de', 'save = Speichern');
    expect(german.text('save')).toBe('Speichern');
    expect(german.text('discard')).toBe('Discard changes');
    expect(plain(german.text('document-count', { count: 10000 }))).toBe('10.000 documents');
  });

  it('is English in a language without a catalog, and says so', () => {
    const vietnamese = createLanguage('vi-vn');
    expect(plain(vietnamese.text('document-count', { count: 10000 }))).toBe('10.000 documents');
    expect(vietnamese).toMatchObject({ code: 'vi-vn', locale: 'en-US', direction: 'ltr' });
    expect(createLanguage('ar-ar')).toMatchObject({ locale: 'en-US', direction: 'ltr' });
    expect(createLanguage('en-gb').locale).toBe('en-GB');
  });

  it.each([
    ['en-us', '1 document', '5 documents'],
    ['pl-pl', '1 dokument', '5 dokumentów'],
    ['ar-ar', 'وثيقة واحدة', '5 وثائق'],
  ])('has the right form for one and for five in %s', (code, one, five) => {
    const texts: Record<string, string> = {
      'pl-pl':
        'document-count = { $count ->\n [one] { $count } dokument\n [few] { $count } dokumenty\n *[many] { $count } dokumentów\n }',
      'ar-ar':
        'document-count = { $count ->\n [one] وثيقة واحدة\n [few] { $count } وثائق\n *[other] { $count } وثيقة\n }',
    };
    const language = createLanguage(code, texts[code]);
    expect(plain(language.text('document-count', { count: 1 }))).toBe(one);
    expect(plain(language.text('document-count', { count: 5 }))).toBe(five);
  });

  it('is never read as markup', () => {
    const language = createLanguage('de-de', 'untitled = <b>{ $id }</b>');
    expect(plain(language.text('untitled', { id: '<i>x</i>' }))).toBe('<b><i>x</i></b>');
  });
});

describe('the writing direction', () => {
  it('follows the script of the texts', () => {
    const directions = ['de', 'ar-ar', 'fa-ir', 'he', 'ar-xb'].map(
      (code) => createLanguage(code, 'save = x').direction,
    );
    expect(directions).toEqual(['ltr', 'rtl', 'rtl', 'rtl', 'rtl']);
  });
});

describe('the test languages', () => {
  const languages = createTestLanguages(catalog('en'));

  it('mark every text and keep placeholders and plural forms', () => {
    const marked = createLanguage('en-xa', languages['en-XA']);
    expect(marked.text('save')).toBe('Sáṽé~');
    expect(plain(marked.text('document-count', { count: 1 }))).toBe('1 ðóçûɱéñţ~~');
  });
});

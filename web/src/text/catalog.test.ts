import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { createTestLanguages } from '../../dev/test-languages.ts';
import { chooseLanguage, createLanguage } from './catalog.ts';

const catalog = (name: string) => readFileSync(new URL(`../../locales/${name}.ftl`, import.meta.url), 'utf8');

/** Fluent puts invisible marks around inserted values, so that writing directions do not mix. */
const plain = (text: string) => text.replace(/[\u2066-\u2069]/g, '');

describe('the choice of the language', () => {
  const available = ['en', 'de', 'pt-BR'];

  it('takes the first wanted language with a catalog and keeps its region', () => {
    expect(chooseLanguage(['fi-FI', 'de-AT', 'en'], available)).toEqual({ catalog: 'de', code: 'de-AT' });
  });

  it('prefers a catalog for the region', () => {
    expect(chooseLanguage(['pt-br'], available).catalog).toBe('pt-BR');
  });

  it('falls back to English', () => {
    expect(chooseLanguage(['fi', 'pt'], available)).toEqual({ catalog: 'en', code: 'en-US' });
  });
});

describe('a text', () => {
  it('has the plural form and the number format of its language', () => {
    const english = createLanguage('en-US');
    const german = createLanguage('de-DE', catalog('de'));
    expect(plain(english.text('document-count', { count: 1 }))).toBe('1 document');
    expect(plain(english.text('document-count', { count: 10000 }))).toBe('10,000 documents');
    expect(plain(german.text('document-count', { count: 10000 }))).toBe('10.000 Dokumente');
  });

  it('appears in English when the translation is missing', () => {
    const german = createLanguage('de-DE', 'save = Speichern');
    expect(german.text('save')).toBe('Speichern');
    expect(german.text('discard')).toBe('Discard changes');
  });

  it('is never read as markup', () => {
    const language = createLanguage('de-DE', 'remove = <b>{ $name }</b>');
    expect(plain(language.text('remove', { name: '<i>x</i>' }))).toBe('<b><i>x</i></b>');
  });
});

describe('the writing direction', () => {
  it('follows the script of the language', () => {
    expect(createLanguage('de').direction).toBe('ltr');
    expect(['ar', 'fa-IR', 'he', 'ar-XB'].map((code) => createLanguage(code).direction)).toEqual(
      Array(4).fill('rtl'),
    );
  });
});

describe('the test languages', () => {
  const languages = createTestLanguages(catalog('en'));

  it('mark every text and keep placeholders and plural forms', () => {
    const marked = createLanguage('en-XA', languages['en-XA']);
    expect(marked.text('save')).toBe('Sáṽé~');
    expect(plain(marked.text('document-count', { count: 1 }))).toBe('1 ðóçûɱéñţ~~');
  });
});

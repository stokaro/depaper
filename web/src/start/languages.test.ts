import { expect, it } from 'vitest';
import { wantedLanguages } from './languages.ts';

it('the language of the user comes before the ones of the browser', () => {
  const browser = ['en-US', 'fr'];
  expect(wantedLanguages('de-de', undefined, browser)).toEqual(['de-DE', 'en-US', 'fr']);
  expect(wantedLanguages('', 'de-de', browser)).toEqual(['de-DE', 'en-US', 'fr']);
  expect(wantedLanguages('pt-br', 'de-de', browser)).toEqual(['pt-BR', 'de-DE', 'en-US', 'fr']);
});

it('no code or an unknown code leaves the choice to the browser', () => {
  for (const chosen of ['', 'not a language', '<b>']) {
    expect(wantedLanguages(chosen, 'x', ['fr'])).toEqual(['fr']);
  }
});

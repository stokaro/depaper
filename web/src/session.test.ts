import { expect, test, vi } from 'vitest';

vi.stubGlobal('document', { baseURI: 'http://localhost/', querySelector: () => null });
const { wantedLanguages } = await import('./session.ts');

test('the language that the user has chosen comes first', () => {
  expect(wantedLanguages('de-de', ['en-US'])).toEqual(['de-DE', 'en-US']);
});

test('the browser decides without a choice, or with one that is no language', () => {
  for (const chosen of [undefined, null, '', 1, 'not a language']) {
    expect(wantedLanguages(chosen, ['en-US'])).toEqual(['en-US']);
  }
});

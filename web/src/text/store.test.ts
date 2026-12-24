import { expect, it } from 'vitest';
import { createLanguage, type Language } from './catalog.ts';
import type { Wishes } from './languages.ts';
import { LanguageStore } from './store.ts';

const wishes = (chosen: string): Wishes => ({ chosen, cookie: undefined, browser: [] });

it('shows the newest wish, also when an older one arrives later', async () => {
  const waiting = new Map<string, (language: Language) => void>();
  const load = ({ chosen }: Wishes) =>
    new Promise<Language>((resolve) => {
      waiting.set(chosen, resolve);
    });
  const store = new LanguageStore(createLanguage('en-us'), load);
  const seen: string[] = [];
  store.subscribe(() => seen.push(store.current().code));
  const both = [store.change(wishes('de-de')), store.change(wishes('fr-fr'))];
  waiting.get('fr-fr')?.(createLanguage('fr-fr'));
  waiting.get('de-de')?.(createLanguage('de-de'));
  await Promise.all(both);
  expect(seen).toEqual(['fr-fr']);
  expect(store.current().code).toBe('fr-fr');
});

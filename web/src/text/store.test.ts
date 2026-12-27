import { expect, it } from 'vitest';
import { createLanguage, type Texts } from './catalog.ts';
import type { Wishes } from './languages.ts';
import { LanguageStore, type Loaded } from './store.ts';

const wishes = (chosen: string): Wishes => ({ chosen, cookie: undefined, browser: [] });

/** Each request waits until the test answers it, for example `de-de page`. */
function server() {
  const waiting = new Map<string, { resolve: (texts: Texts) => void; reject: () => void }>();
  const read = (name: string) =>
    new Promise<Texts>((resolve, reject) => {
      waiting.set(name, { resolve, reject });
    });
  const language = (code: string): Loaded => ({
    language: createLanguage(code, ''),
    read: (part) => read(`${code} ${part}`),
  });
  const store = new LanguageStore(language('en-us'), async ({ chosen }, parts) => {
    const next = language(chosen);
    for (const texts of await Promise.all([read(chosen), ...parts.map(next.read)])) next.language.add(texts);
    return next;
  });
  const seen: string[] = [];
  store.subscribe(() => seen.push(store.current().code));
  const settle = () => new Promise((resolve) => setTimeout(resolve));
  return {
    store,
    seen,
    asked: () => [...waiting.keys()],
    async answer(name: string, own = '') {
      waiting.get(name)?.resolve({ own, english: '' });
      waiting.delete(name);
      await settle();
    },
    async refuse(name: string) {
      waiting.get(name)?.reject();
      waiting.delete(name);
      await settle();
    },
  };
}

it('shows the newest wish, also when an older one arrives later', async () => {
  const { store, seen, answer } = server();
  const both = [store.change(wishes('de-de')), store.change(wishes('fr-fr'))];
  await answer('fr-fr');
  await answer('de-de');
  await Promise.all(both);
  expect(seen).toEqual(['fr-fr']);
  expect(store.current().code).toBe('fr-fr');
});

it('loads the texts of a part once, and tells nobody', async () => {
  const { store, seen, asked, answer } = server();
  const page = store.need('page');
  await answer('en-us page', 'save = A page');
  await page;
  expect(store.current().text('save')).toBe('A page');
  await store.need('page');
  expect(asked()).toEqual([]);
  expect(seen).toEqual([]);
});

it('changes the language when it has the texts of all parts on the page', async () => {
  const { store, seen, asked, answer } = server();
  const page = store.need('page');
  await answer('en-us page', 'save = Save');
  await page;
  const change = store.change(wishes('de-de'));
  await answer('de-de');
  expect(asked()).toEqual(['de-de page']);
  expect(seen).toEqual([]);
  await answer('de-de page', 'save = Speichern');
  await change;
  expect(store.current().text('save')).toBe('Speichern');
});

it('has the texts of a part that comes during a change in the new language', async () => {
  const { store, answer } = server();
  // This one arrives while the page still has the old language.
  const early = store.need('early');
  const late = store.need('late');
  const change = store.change(wishes('de-de'));
  await answer('en-us early', 'save = Save');
  await early;
  await answer('de-de');
  await answer('de-de');
  await answer('de-de early', 'save = Speichern');
  await change;
  // This one arrives in a language that nobody sees any more.
  await answer('en-us late', 'discard = Discard');
  await answer('de-de late', 'discard = Verwerfen');
  await late;
  expect(store.current().text('save')).toBe('Speichern');
  expect(store.current().text('discard')).toBe('Verwerfen');
});

it('tries again when the texts of a part have not arrived', async () => {
  const { store, answer, refuse } = server();
  const first = expect(store.need('page')).rejects.toBeUndefined();
  await refuse('en-us page');
  await first;
  const second = store.need('page');
  await answer('en-us page', 'save = Save');
  await second;
  expect(store.current().text('save')).toBe('Save');
});

it('keeps the language when the new one does not arrive', async () => {
  const { store, seen, refuse } = server();
  const change = expect(store.change(wishes('de-de'))).rejects.toBeUndefined();
  await refuse('de-de');
  await change;
  expect(store.current().code).toBe('en-us');
  expect(seen).toEqual([]);
});

import states from 'virtual:language-states';
import testLanguages from 'virtual:test-languages';
import { createLanguage, type Language } from './catalog.ts';
import { catalogFor, chooseLanguage, type Wishes } from './languages.ts';

const files = import.meta.glob<string>(['../../locales/*.ftl', '!../../locales/en.ftl'], {
  query: '?raw',
  import: 'default',
});
const loaders = new Map(
  Object.entries(files).map(([path, load]) => [path.replace(/^.*\/|\.ftl$/g, ''), load] as const),
);
for (const [name, source] of Object.entries(testLanguages)) loaders.set(name, async () => source);

export const catalogs: readonly string[] = ['en', ...loaders.keys()];

/** How much of a language is translated. */
export const percentOf = (catalog: string): number => states[catalog] ?? 100;

/** Loads the texts of the language that fits best. English is always there and needs no request. */
export async function loadLanguage(wishes: Wishes): Promise<Language> {
  const { code, spoken } = chooseLanguage(wishes, catalogs);
  try {
    return createLanguage(code, await loaders.get(catalogFor(spoken, catalogs) ?? '')?.(), spoken);
  } catch {
    // The interface must start, also if the file of the language cannot be loaded.
    return createLanguage(code);
  }
}

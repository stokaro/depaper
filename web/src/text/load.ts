import testLanguages from 'virtual:test-languages';
import { chooseLanguage, createLanguage, type Language } from './catalog.ts';

const files = import.meta.glob<string>(['../../locales/*.ftl', '!../../locales/en.ftl'], {
  query: '?raw',
  import: 'default',
});
const loaders = new Map(
  Object.entries(files).map(([path, load]) => [path.replace(/^.*\/|\.ftl$/g, ''), load] as const),
);
for (const [name, source] of Object.entries(testLanguages)) loaders.set(name, async () => source);

/** Loads the catalog for the languages of the browser. English is always there and needs no request. */
export async function loadLanguage(wanted: readonly string[]): Promise<Language> {
  const { catalog, code } = chooseLanguage(wanted, ['en', ...loaders.keys()]);
  try {
    return createLanguage(code, await loaders.get(catalog)?.());
  } catch {
    // The interface must start, also if the file of the language cannot be loaded.
    return createLanguage('en-US');
  }
}

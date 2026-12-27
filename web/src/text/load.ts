import { catalogs, states, version } from 'virtual:texts';
import { createLanguage, type Texts } from './catalog.ts';
import { catalogFor, chooseLanguage, type Wishes } from './languages.ts';
import { LanguageStore, type Loaded } from './store.ts';

export { catalogs };

/** How much of a language is translated. */
export const percentOf = (catalog: string): number => states[catalog] ?? 100;

async function read(catalog: string, part: string): Promise<Texts> {
  const address = new URL(`assets/texts/${version}/${catalog}/${part}.json`, document.baseURI);
  const answer = await fetch(address);
  if (!answer.ok) throw new Error(`${address.pathname} has the status ${answer.status}`);
  return answer.json();
}

/** Loads the texts of the language that fits best. The start has the English ones already. */
async function load(wishes: Wishes, parts: readonly string[] = []): Promise<Loaded> {
  const { code, spoken } = chooseLanguage(wishes, catalogs);
  const catalog = catalogFor(spoken, catalogs) ?? 'en';
  const [start, ...others] = await Promise.all([
    catalog === 'en' ? undefined : read(catalog, 'start'),
    ...parts.map((part) => read(catalog, part)),
  ]);
  const language = createLanguage(code, start?.own, spoken);
  for (const texts of others) if (texts) language.add(texts);
  return { language, read: (part) => read(catalog, part) };
}

let store: LanguageStore | undefined;

export async function startLanguage(wishes: Wishes): Promise<LanguageStore> {
  let first: Loaded;
  try {
    first = await load(wishes);
  } catch {
    // The interface must start, also if the file of the language cannot be loaded.
    const { code } = chooseLanguage(wishes, catalogs);
    first = { language: createLanguage(code), read: (part) => read('en', part) };
  }
  store = new LanguageStore(first, load);
  return store;
}

/**
 * Waits for the script of a part and for its texts. Nobody writes this call: the build puts it around each
 * `import()` of a file with own texts, see scripts/text-parts.ts.
 */
export async function withTexts<Module>(part: string, script: Promise<Module>): Promise<Module> {
  const [module] = await Promise.all([script, store?.need(part)]);
  return module;
}

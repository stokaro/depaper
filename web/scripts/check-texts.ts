/**
 * Checks both text catalogs: every text of the interface is used, no translation has an unknown name or other
 * placeholders, and no text stands directly in the code. TypeScript already refuses an unknown name in the
 * code, and Biome refuses a text between two tags. The compiler does the same for the server.
 */

import { globSync, readFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import {
  type CatalogName,
  type CatalogText,
  folders,
  readCatalogs,
  root,
  translatedPercent,
} from './catalog.ts';
import { type Literal, literalsIn, parse } from './syntax.ts';
import { namesIn, unclearImportsIn } from './text-parts.ts';

const placeholders = (text: CatalogText) => [...text.placeholders.keys()].sort().join(', ') || 'none';

export function compareCatalogs(
  english: Map<string, CatalogText>,
  other: Map<string, CatalogText>,
): string[] {
  return [...other].flatMap(([id, text]) => {
    const source = english.get(id);
    if (!source) return [`${id} does not exist in English`];
    // Nobody sees an old translation, and its placeholders belong to the former text.
    if (text.isOld || placeholders(source) === placeholders(text)) return [];
    return [`${id} has the placeholders ${placeholders(text)}, but English has ${placeholders(source)}`];
  });
}

/** What users see or hear: attributes of elements, and fields of a notice or of an entry in a list. */
const visible =
  /^(?:aria-label|aria-description|title|alt|placeholder|label|hint|note|text|details|description)$/;
/** These have names of styles and of parts, and never a text. */
const technical = /^(?:style|className|id|key|lang|dir|role|type|d|viewBox|transform)$/;

/** The name of the product is the same in all languages, and so are the names of keys. */
const names = /^(?:Depaper|Ctrl|Cmd|Shift|Escape|Enter|Tab|Space|Backspace|Delete|Control|Meta|Alt)$/;

const hasWord = (text: string) => /\p{L}{2}/u.test(text) && !names.test(text);
/** The names of texts, colors and parts have no space and no capital letter at the start. */
const isText = (text: string) => hasWord(text) && /^\p{Lu}|\s/u.test(text);
/** A word or a sentence with a capital letter, or some words in a row. */
const isWritten = (text: string) =>
  hasWord(text) && /^\p{Lu}[\p{L}'’]*\s+\p{L}|^\p{Lu}\p{Ll}+$|\p{L}{2,}\s\p{L}{2,}\s\p{L}{2,}/u.test(text);

function belongsIntoCatalog({ words, place }: Literal, isComponent: boolean): boolean {
  if (place.kind === 'child') return hasWord(words);
  if ('name' in place && visible.test(place.name))
    return place.kind === 'attribute' ? hasWord(words) : isText(words);
  return isComponent && isWritten(words);
}

/** Finds texts that belong into the catalog, each with its line. */
export const textsInCode = (code: string, isComponent = true): string[] =>
  literalsIn(parse(code, isComponent ? 'code.tsx' : 'code.ts'), technical)
    .filter((literal) => belongsIntoCatalog(literal, isComponent))
    .map(({ line, source }) => `${line}: ${source}`);

export function check(): { problems: string[]; notes: string[] } {
  const problems: string[] = [];
  const files = globSync('src/**/*.{ts,tsx}', { cwd: root }).filter(
    (file) => !/\.test\.ts$|(?:api\/(?:schema|parameters)|text\/messages)\.ts$/.test(file),
  );
  const code = files.map((file) => ({ file, content: readFileSync(join(root, file), 'utf8') }));
  for (const { file, content } of code) {
    // Its texts are examples for contributors. No release has this page.
    if (file.endsWith('gallery-page.tsx')) continue;
    for (const found of textsInCode(content, file.endsWith('.tsx')))
      problems.push(`${file}:${found} is not in the catalog`);
  }

  const notes: string[] = [];
  for (const catalog of Object.keys(folders) as CatalogName[]) {
    const catalogs = readCatalogs(folders[catalog]);
    const english = catalogs.get('en');
    if (!english) throw new Error(`${folders[catalog]} has no English texts`);
    if (catalog === 'interface') {
      const names = new Set(english.keys());
      const used = new Set<string>();
      for (const { file, content } of code) {
        const parsed = parse(content, basename(file));
        const found = namesIn(parsed, names);
        for (const name of found.names) used.add(name);
        // The build could not know which part needs the text.
        for (const place of found.unclear) problems.push(`${file}:${place} is the name of no text`);
        for (const place of unclearImportsIn(parsed)) problems.push(`${file}:${place} has no fixed name`);
      }
      for (const id of names) if (!used.has(id)) problems.push(`${catalog}, en.ftl: ${id} is not used`);
    }
    for (const [language, texts] of catalogs) {
      if (language === 'en') continue;
      for (const problem of compareCatalogs(english, texts))
        problems.push(`${catalog}, ${language}.ftl: ${problem}`);
      const old = [...texts.values()].filter(({ isOld }) => isOld).length;
      const missing = [...english.keys()].filter((id) => !texts.has(id)).length;
      const open = old || missing ? ` (${missing} missing, ${old} old)` : '';
      notes.push(`${language}, ${catalog}: ${translatedPercent(english, texts)} percent${open}`);
    }
  }
  return { problems, notes };
}

if (process.argv[1] === import.meta.filename) {
  const { problems, notes } = check();
  for (const problem of problems) console.error(problem);
  console.log(['Translated texts', ...notes].join('\n  '));
  process.exitCode = problems.length ? 1 : 0;
}

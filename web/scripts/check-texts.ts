/**
 * Checks both text catalogs: every text of the interface is used, no translation has an unknown name or other
 * placeholders, and no text stands directly in the code. TypeScript already refuses an unknown name in the
 * code, and Biome refuses a text between two tags. The compiler does the same for the server.
 */

import { globSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  type CatalogName,
  type CatalogText,
  folders,
  readCatalogs,
  root,
  translatedPercent,
} from './catalog.ts';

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
const visible = 'aria-label|aria-description|title|alt|placeholder|label|hint|note|text|details|description';
const quoted = /'(?:[^'\\\n]|\\.)*'|"[^"\n]*"|`[^`]*`/.source;
const attribute = new RegExp(`(?:^|\\s)(?:${visible})=\\{?(${quoted})`, 'gu');
const property = new RegExp(`(?:^|[\\s{,(])(?:${visible}):\\s*(${quoted})`, 'gu');
const child = new RegExp(`(?:>|\\})\\s*\\{(${quoted})\\}`, 'gu');
const anyLiteral = new RegExp(`(${quoted})`, 'gu');

/** The name of the product is the same in all languages. */
const names = new Set(['Depaper']);

const words = (literal: string) =>
  literal
    .slice(1, -1)
    .replace(/\$\{[^}]*\}/g, '')
    .trim();
const hasWord = (text: string) => /\p{L}{2}/u.test(text) && !names.has(text);
/** The names of texts, colors and parts have no space and no capital letter at the start. */
const isText = (text: string) => hasWord(text) && /^\p{Lu}|\s/u.test(text);
const isSentence = (text: string) => /^\p{Lu}[\p{L}'’]*\s+\p{L}|\p{L}{2,}\s\p{L}{2,}\s\p{L}{2,}/u.test(text);

const withoutComments = (code: string) =>
  code
    .replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, ' '))
    .replace(/(^|\s)\/\/.*$/gm, '$1');

/** Finds texts that belong into the catalog, each with its line. */
export function textsInCode(source: string, isComponent = true): string[] {
  const code = withoutComments(source);
  const found = new Map<number, string>();
  const look = (pattern: RegExp, isWrong: (text: string) => boolean) => {
    for (const match of code.matchAll(pattern)) {
      const literal = match[1] ?? '';
      const place = match.index + match[0].lastIndexOf(literal);
      // An error for the console is for developers.
      const before = code.slice(code.lastIndexOf('\n', place) + 1, place);
      if (isWrong(words(literal)) && !/Error\(|console\.|^import /.test(before)) found.set(place, literal);
    }
  };
  look(attribute, hasWord);
  look(property, isText);
  if (isComponent) {
    look(child, hasWord);
    look(anyLiteral, isSentence);
  }
  return [...found]
    .sort(([one], [other]) => one - other)
    .map(([place, literal]) => `${code.slice(0, place).split('\n').length}: ${literal}`);
}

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
      for (const id of english.keys())
        if (!code.some(({ content }) => content.includes(`'${id}'`)))
          problems.push(`${catalog}, en.ftl: ${id} is not used`);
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

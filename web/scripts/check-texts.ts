/**
 * Checks the text catalogs: every text of the English catalog is used, no
 * translation has an unknown name or other placeholders, and no text stands
 * directly in the code. TypeScript already refuses an unknown name in the code,
 * and Biome refuses a text between two tags.
 */

import { globSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { type CatalogText, readCatalogs, root } from './catalog.ts';

const placeholders = (text: CatalogText) => [...text.placeholders.keys()].sort().join(', ') || 'none';

export function compareCatalogs(
  english: Map<string, CatalogText>,
  other: Map<string, CatalogText>,
): string[] {
  return [...other].flatMap(([id, text]) => {
    const source = english.get(id);
    if (!source) return [`${id} does not exist in English`];
    if (placeholders(source) === placeholders(text)) return [];
    return [`${id} has the placeholders ${placeholders(text)}, but English has ${placeholders(source)}`];
  });
}

/** Attributes that users see or hear. A text in one of them belongs to the catalog. */
const visibleAttribute =
  /\b(?:aria-label|aria-description|title|alt|placeholder|label|hint)="[^"]*\p{L}[^"]*"/gu;

export function textsInCode(code: string): string[] {
  return [...code.matchAll(visibleAttribute)].map(([found]) => found);
}

export function check(): { problems: string[]; notes: string[] } {
  const problems: string[] = [];
  const catalogs = readCatalogs();
  const english = catalogs.get('en') ?? new Map<string, CatalogText>();
  const files = globSync('src/**/*.{ts,tsx}', { cwd: root }).filter(
    (file) => !/\.test\.ts$|(?:api\/schema|text\/messages)\.ts$/.test(file),
  );

  const code = files.map((file) => ({ file, content: readFileSync(join(root, file), 'utf8') }));
  for (const { file, content } of code) {
    // Its texts are examples for contributors. No release has this page.
    if (file.endsWith('gallery-page.tsx')) continue;
    for (const found of textsInCode(content)) problems.push(`${file}: ${found} is not in the catalog`);
  }
  for (const id of english.keys()) {
    if (!code.some(({ content }) => content.includes(`'${id}'`))) problems.push(`en.ftl: ${id} is not used`);
  }
  const notes: string[] = [];
  for (const [language, texts] of catalogs) {
    for (const problem of compareCatalogs(english, texts)) problems.push(`${language}.ftl: ${problem}`);
    const translated = [...texts.keys()].filter((id) => english.has(id)).length;
    notes.push(`${language}: ${Math.floor((translated / english.size) * 100)} percent`);
  }
  return { problems, notes };
}

if (process.argv[1] === import.meta.filename) {
  const { problems, notes } = check();
  for (const problem of problems) console.error(problem);
  console.log(`Texts translated: ${notes.join(', ')}`);
  process.exitCode = problems.length ? 1 : 0;
}

/**
 * Writes the types that follow from other files: the API types from the API
 * description, and the names and placeholders of all texts from the English
 * catalog. With --check it only reports files that are out of date.
 */

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import openapiTS, { astToString } from 'openapi-typescript';
import { readCatalogs, root } from './catalog.ts';

function messageTypes(): string {
  const lines = [
    '// Written by `pnpm generate` from locales/en.ftl. Do not edit.',
    '',
    'export interface Messages {',
  ];
  for (const [id, text] of readCatalogs().get('en') ?? []) {
    const fields = [...text.placeholders].map(
      ([name, kind]) => `${name}: ${kind === 'number' ? 'number' : 'string | number'}`,
    );
    lines.push(`  '${id}': ${fields.length ? `{ ${fields.join('; ')} }` : 'undefined'};`);
  }
  return `${lines.join('\n')}\n}\n`;
}

async function apiTypes(): Promise<string> {
  const description = new URL('../api/openapi.yaml', import.meta.url);
  return `// Written by \`pnpm generate\` from api/openapi.yaml. Do not edit.\n\n${astToString(await openapiTS(description))}`;
}

const check = process.argv.includes('--check');
let stale = false;
for (const [path, content] of [
  ['src/api/schema.ts', await apiTypes()],
  ['src/text/messages.ts', messageTypes()],
] as const) {
  if (!check) {
    writeFileSync(join(root, path), content);
  } else if (readFileSync(join(root, path), 'utf8') !== content) {
    console.error(`${path} is out of date. Run pnpm generate.`);
    stale = true;
  }
}
process.exitCode = stale ? 1 : 0;

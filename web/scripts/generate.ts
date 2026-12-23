/**
 * Writes the code that follows from other files: the API types and the names of
 * the filters from the API description, and the names and placeholders of all
 * texts from the English catalog. With --check it only reports files that are out of date.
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

const read = (name: string) => JSON.parse(readFileSync(join(root, 'api', name), 'utf8'));

// A test of the server writes this file, see crates/http/tests/description.rs.
const description = read('description.json');
/** The names of the parameters that the server really has. */
const listParameters: { in: string; name: string }[] = description.paths['/api/documents/'].get.parameters;

// What the interface uses before the server has it: the upload (#35), the tasks (#110) and the order (#33).
// The pull request that brings one of them to the server takes it out of this file.
const upcoming = read('upcoming.json');
Object.assign(description.paths, upcoming.paths);
Object.assign(description.components.schemas, upcoming.schemas);
description.paths['/api/documents/'].get.parameters = [...listParameters, ...upcoming.documentParameters];

const fromDescription = '// Written by `pnpm generate` from the files in api/. Do not edit.\n\n';

const apiTypes = async () => fromDescription + astToString(await openapiTS(description));

/** The server ignores an unknown parameter without a word. With the names, the interface can say so. */
function filterNames(): string {
  const names = listParameters
    .filter((parameter) => parameter.in === 'query')
    .map(({ name }) => `  '${name}',\n`);
  return `${fromDescription}export const documentParameters: readonly string[] = [\n${names.join('')}];\n`;
}

const check = process.argv.includes('--check');
let stale = false;
for (const [path, content] of [
  ['src/api/schema.ts', await apiTypes()],
  ['src/api/parameters.ts', filterNames()],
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

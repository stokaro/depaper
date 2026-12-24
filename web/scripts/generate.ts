/**
 * Writes the code that follows from other files: the API types and the names of
 * the filters from the API description, and the names and placeholders of all
 * texts from the English catalog. With --check it only reports files that are out of date.
 */

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import openapiTS, { astToString } from 'openapi-typescript';
import { type Placeholder, readCatalogs, root } from './catalog.ts';

function typeOf(takes: Placeholder): string {
  if (typeof takes === 'object') return takes.map((word) => `'${word}'`).join(' | ');
  return takes === 'number' ? 'number' : 'string | number';
}

function messageTypes(): string {
  const lines = [
    '// Written by `pnpm generate` from locales/en.ftl. Do not edit.',
    '',
    'export interface Messages {',
  ];
  for (const [id, text] of readCatalogs().get('en') ?? []) {
    const fields = [...text.placeholders].map(([name, takes]) => `${name}: ${typeOf(takes)}`);
    lines.push(`  '${id}': ${fields.length ? `{ ${fields.join('; ')} }` : 'undefined'};`);
  }
  return `${lines.join('\n')}\n}\n`;
}

const read = (name: string) => JSON.parse(readFileSync(join(root, 'api', name), 'utf8'));

// A test of the server writes this file, see crates/http/tests/description.rs.
const description = read('description.json');
interface ListParameter {
  in: string;
  name: string;
  description?: string;
  schema: { type: Exclude<ParameterKind, 'date' | 'date-time' | 'refused'>; format?: 'date' | 'date-time' };
}
/** The parameters that the server really has. */
const listParameters: ListParameter[] = description.paths['/api/documents/'].get.parameters;

const fromDescription = '// Written by `pnpm generate` from the files in api/. Do not edit.\n\n';

const apiTypes = async () => fromDescription + astToString(await openapiTS(description));

type ParameterKind = 'boolean' | 'date' | 'date-time' | 'integer' | 'string' | 'refused';

/**
 * The server ignores an unknown parameter without a word. With the names, the interface can say so. Some
 * names are only there to be refused, because Depaper does not have the filter yet.
 */
function parameterKinds(): string {
  const kindOf = ({ description = '', schema }: ListParameter): ParameterKind =>
    description.endsWith('and refuses it.') ? 'refused' : (schema.format ?? schema.type);
  const kinds = listParameters
    .filter((parameter) => parameter.in === 'query')
    .map((parameter) => `  ${parameter.name}: '${kindOf(parameter)}',\n`);
  return [
    `${fromDescription}export type ParameterKind = `,
    "'boolean' | 'date' | 'date-time' | 'integer' | 'string' | 'refused';\n\n",
    `export const documentParameters: Readonly<Record<string, ParameterKind>> = {\n${kinds.join('')}};\n`,
  ].join('');
}

const check = process.argv.includes('--check');
let stale = false;
for (const [path, content] of [
  ['src/api/schema.ts', await apiTypes()],
  ['src/api/parameters.ts', parameterKinds()],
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

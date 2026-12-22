/**
 * Refuses packages whose license is not permissive. The list of shipped
 * packages goes into the build as licenses/packages.md.
 */

import { execFileSync } from 'node:child_process';
import { root } from './catalog.ts';

const permissive = new Set([
  '0BSD',
  'Apache-2.0',
  'BSD-2-Clause',
  'BSD-3-Clause',
  'CC0-1.0',
  'ISC',
  'MIT',
  // The license of the Python language, used by one build tool.
  'Python-2.0',
]);

/** Fonts may ship under the Open Font License. It asks only that a changed font gets another name. */
const fonts = /^@fontsource(?:-variable)?\//;

/** `MIT OR GPL-3.0` offers a choice, `MIT AND GPL-3.0` asks for both. */
export function isAccepted(name: string, license: string): boolean {
  if (license === 'OFL-1.1') return fonts.test(name);
  const choices = license.replace(/^\((.*)\)$/, '$1').split(' OR ');
  return choices.some((choice) =>
    choice
      .replace(/[()]/g, '')
      .split(' AND ')
      .every((part) => permissive.has(part.trim())),
  );
}

if (process.argv[1] === import.meta.filename) {
  const output = execFileSync('pnpm', ['licenses', 'list', '--json'], { cwd: root, encoding: 'utf8' });
  const packages = Object.entries(JSON.parse(output) as Record<string, { name: string }[]>).flatMap(
    ([license, entries]) => entries.map(({ name }) => ({ name, license })),
  );
  const refused = packages.filter(({ name, license }) => !isAccepted(name, license));
  for (const { name, license } of refused)
    console.error(`${name} has the license ${license}, which is not permissive`);
  console.log(`Licenses checked: ${packages.length} packages`);
  process.exitCode = refused.length || !packages.length ? 1 : 0;
}

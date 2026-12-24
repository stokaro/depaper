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

/**
 * `MIT OR GPL-3.0` offers a choice, `MIT AND GPL-3.0` asks for both. AND binds
 * stronger than OR. What does not follow the grammar of SPDX is refused.
 */
export function isAccepted(name: string, license: string): boolean {
  if (license === 'OFL-1.1') return fonts.test(name);
  const parts = license.match(/[()]|[^\s()]+/g) ?? [];
  let understood = true;
  const one = (): boolean => {
    const part = parts.shift() ?? ')';
    understood &&= ![')', 'AND', 'OR'].includes(part);
    if (part !== '(') return permissive.has(part);
    const inside = any();
    understood &&= parts.shift() === ')';
    return inside;
  };
  const all = (): boolean => {
    let accepted = one();
    while (parts[0] === 'AND' && parts.shift()) accepted = one() && accepted;
    return accepted;
  };
  const any = (): boolean => {
    let accepted = all();
    while (parts[0] === 'OR' && parts.shift()) accepted = all() || accepted;
    return accepted;
  };
  return any() && understood && !parts.length;
}

/** The first version of the Liberation fonts names its license, the GPL with exceptions, only by this address. */
const copyleft = /GNU (?:Lesser |Affero |Library )?General Public License|LiberationFontLicense/i;

/** Finds the words of a GNU license in a text or a font. Fonts have two bytes for each letter of them. */
export function findCopyleft(content: string | Uint8Array): string | undefined {
  const text = typeof content === 'string' ? content : Buffer.from(content).toString('latin1');
  return copyleft.exec(text.replaceAll('\0', ''))?.[0];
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

/**
 * The commands for the translation of the texts, see docs/translations.md:
 *
 *   pnpm texts                         the state of each language
 *   pnpm texts missing <language>      the English texts that have no translation, or an old one
 *   pnpm texts changed <name>...       marks all translations of these texts as old
 *   pnpm texts confirm <language> <name>...   the translation is right again
 *
 * `changed` reads the former English text from the last commit. With `--since <commit>` it reads another one.
 */

import { execFileSync } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { parseArgs } from 'node:util';
import { Message, Resource, serialize } from '@fluent/syntax';
import {
  type CatalogName,
  folders,
  isMessage,
  isOld,
  languagesIn,
  oldMark,
  readEntries,
  readSource,
  root,
} from './catalog.ts';
import { check } from './check-texts.ts';

const messagesOf = (source: string, name: string) =>
  new Map(
    readEntries(source, name)
      .filter(isMessage)
      .map((message) => [message.id.name, message]),
  );

/** The text of a message in one line, for a comment. */
export function textOf({ id, value, attributes }: Message): string {
  const written = serialize(new Resource([new Message(id, value, attributes)]), {});
  return written
    .slice(id.name.length + 2)
    .trim()
    .replace(/\s*\n\s*/g, ' ');
}

/** Puts the mark above a translation. It keeps the oldest text, because the translation belongs to that one. */
export function markOld(source: string, id: string, former: string): string {
  const message = messagesOf(source, 'catalog').get(id);
  if (!message || isOld(message)) return source;
  return source.replace(new RegExp(`^${id} =`, 'm'), `# ${oldMark} ${former}\n${id} =`);
}

export function confirmText(source: string, id: string): string {
  const lines = source.split('\n');
  const place = lines.findIndex((line) => line.startsWith(`${id} =`));
  let first = place;
  while (lines[first - 1]?.startsWith('#')) first -= 1;
  return lines
    .filter((line, index) => index < first || index >= place || !line.startsWith(`# ${oldMark}`))
    .join('\n');
}

/** The entries of the English catalog that a translator has to write, with their comments. */
export function missingTexts(english: string, translation: string): string {
  const known = messagesOf(translation, 'translation');
  return [...messagesOf(english, 'en.ftl')]
    .filter(([id]) => {
      const message = known.get(id);
      return !message || isOld(message);
    })
    .map(([, message]) => serialize(new Resource([message]), {}))
    .join('');
}

function formerSource(folder: string, commit: string): string {
  const path = relative(join(root, '..'), join(folder, 'en.ftl'));
  return execFileSync('git', ['show', `${commit}:${path}`], { cwd: join(root, '..'), encoding: 'utf8' });
}

const catalogNames = Object.keys(folders) as CatalogName[];

function run(): void {
  const { positionals, values } = parseArgs({
    allowPositionals: true,
    options: { since: { type: 'string', default: 'HEAD' } },
  });
  const [command, ...rest] = positionals;
  if (!command) {
    console.log(check().notes.join('\n'));
    return;
  }
  if (command === 'missing' && rest.length === 1) {
    for (const name of catalogNames) {
      const folder = folders[name];
      const [language = ''] = rest;
      const translation = languagesIn(folder).includes(language) ? readSource(folder, language) : '';
      console.log(`### ${relative(join(root, '..'), folder)}/${language}.ftl\n`);
      console.log(missingTexts(readSource(folder, 'en'), translation));
    }
    return;
  }
  if (command === 'changed' && rest.length) {
    for (const id of rest) {
      const name = catalogNames.find((one) => messagesOf(readSource(folders[one], 'en'), 'en.ftl').has(id));
      if (!name) throw new Error(`No catalog has the text ${id}.`);
      const folder = folders[name];
      const now = messagesOf(readSource(folder, 'en'), 'en.ftl').get(id) as Message;
      const former = messagesOf(formerSource(folder, values.since), 'en.ftl').get(id);
      if (!former || textOf(former) === textOf(now))
        throw new Error(
          `${id} has the same English text in ${values.since}. Change it first, or name an older commit with --since.`,
        );
      for (const language of languagesIn(folder).filter((one) => one !== 'en'))
        writeFileSync(
          join(folder, `${language}.ftl`),
          markOld(readSource(folder, language), id, textOf(former)),
        );
    }
    return;
  }
  const [language = '', ...ids] = rest;
  if (command === 'confirm' && ids.length) {
    for (const id of ids) {
      const name = catalogNames.find(
        (one) =>
          languagesIn(folders[one]).includes(language) &&
          messagesOf(readSource(folders[one], language), language).has(id),
      );
      if (!name) throw new Error(`No catalog has a translation of ${id} into ${language}.`);
      const file = join(folders[name], `${language}.ftl`);
      writeFileSync(file, confirmText(readSource(folders[name], language), id));
    }
    return;
  }
  throw new Error('Use: pnpm texts [missing <language> | changed <name>... | confirm <language> <name>...]');
}

if (process.argv[1] === import.meta.filename) {
  try {
    run();
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}

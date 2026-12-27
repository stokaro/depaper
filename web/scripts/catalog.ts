/** Reads the text catalogs of the interface and of the server for the generator, the checks and the build. */

import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  type BaseNode,
  type Entry,
  type Message,
  parse,
  Resource,
  type SelectExpression,
  serialize,
  type VariableReference,
  Visitor,
} from '@fluent/syntax';

export const root = join(import.meta.dirname, '..');

/** The two catalogs. Each folder has one file for each language, and English is the source of all others. */
export const folders = {
  interface: join(root, 'locales'),
  server: join(root, '../crates/texts/locales'),
} as const;
export type CatalogName = keyof typeof folders;

/** What a placeholder takes: a number that chooses a plural form, one of some words, or any text. */
export type Placeholder = 'text' | 'number' | readonly string[];

export interface CatalogText {
  placeholders: Map<string, Placeholder>;
  /** The English text has another meaning since this translation was written. */
  isOld: boolean;
}

/** Stands in the comment above a translation, with the former English text behind it. */
export const oldMark = 'OLD:';

export const isOld = ({ comment }: Message): boolean =>
  comment?.content.split('\n').some((line) => line.startsWith(oldMark)) ?? false;

const pluralForms = new Set(['zero', 'one', 'two', 'few', 'many', 'other']);

class PlaceholderFinder extends Visitor {
  readonly found = new Map<string, Placeholder>();

  visitSelectExpression(node: BaseNode): void {
    const { selector, variants } = node as SelectExpression;
    if (selector.type === 'VariableReference') {
      const words = variants.flatMap(({ key }) => (key.type === 'Identifier' ? [key.name] : []));
      const isNumber = words.every((word) => pluralForms.has(word));
      this.found.set((selector as VariableReference).id.name, isNumber ? 'number' : words);
    }
    this.genericVisit(node);
  }

  visitVariableReference(node: BaseNode): void {
    const { name } = (node as VariableReference).id;
    if (!this.found.has(name)) this.found.set(name, 'text');
  }
}

export function readEntries(source: string, name: string): Entry[] {
  return parse(source, {}).body.map((entry) => {
    if (entry.type === 'Junk')
      throw new Error(`${name}: this is not valid Fluent:\n${(entry as { content: string }).content}`);
    return entry as Entry;
  });
}

export const isMessage = (entry: Entry): entry is Message => entry.type === 'Message';

export function readCatalog(source: string, name: string): Map<string, CatalogText> {
  const texts = new Map<string, CatalogText>();
  for (const message of readEntries(source, name).filter(isMessage)) {
    if (texts.has(message.id.name)) throw new Error(`${name}: ${message.id.name} is defined twice`);
    const finder = new PlaceholderFinder();
    finder.visit(message);
    texts.set(message.id.name, { placeholders: finder.found, isOld: isOld(message) });
  }
  return texts;
}

export const languagesIn = (folder: string): string[] =>
  existsSync(folder)
    ? readdirSync(folder)
        .filter((file) => file.endsWith('.ftl'))
        .map((file) => file.replace('.ftl', ''))
        .sort()
    : [];

export const readSource = (folder: string, language: string): string =>
  readFileSync(join(folder, `${language}.ftl`), 'utf8');

export function readCatalogs(folder: string = folders.interface): Map<string, Map<string, CatalogText>> {
  return new Map(
    languagesIn(folder).map((language) => [
      language,
      readCatalog(readSource(folder, language), `${language}.ftl`),
    ]),
  );
}

/** How many of the English texts have a translation that is not old, in whole percent. */
export function translatedPercent(
  english: ReadonlyMap<string, CatalogText>,
  texts: ReadonlyMap<string, CatalogText>,
): number {
  const done = [...texts].filter(([id, text]) => english.has(id) && !text.isOld).length;
  return english.size ? Math.floor((done / english.size) * 100) : 0;
}

/** The texts that users see. Comments are for translators, and an old translation is not shown. */
export function shownMessages(source: string, name: string): Message[] {
  const messages = readEntries(source, name).filter(isMessage);
  const shown = messages.filter((message) => !isOld(message));
  for (const message of shown) message.comment = null;
  return shown;
}

export const write = (messages: Message[]): string => serialize(new Resource(messages), {});

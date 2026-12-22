/** Reads the text catalogs for the generator and the checks. */

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { type Message, parse, Visitor } from '@fluent/syntax';

export const root = join(import.meta.dirname, '..');

export interface CatalogText {
  /** Placeholders in the text, with `number` for those that choose a plural form. */
  placeholders: Map<string, 'text' | 'number'>;
}

class PlaceholderFinder extends Visitor {
  readonly found = new Map<string, 'text' | 'number'>();

  visitSelectExpression(node: Parameters<Visitor['genericVisit']>[0]): void {
    const { selector } = node as unknown as { selector: { type: string; id?: { name: string } } };
    if (selector.type === 'VariableReference' && selector.id) this.found.set(selector.id.name, 'number');
    this.genericVisit(node);
  }

  visitVariableReference(node: Parameters<Visitor['genericVisit']>[0]): void {
    const { name } = (node as unknown as { id: { name: string } }).id;
    if (!this.found.has(name)) this.found.set(name, 'text');
  }
}

export function readCatalog(source: string, name: string): Map<string, CatalogText> {
  const texts = new Map<string, CatalogText>();
  for (const entry of parse(source, {}).body) {
    if (entry.type === 'Junk') throw new Error(`${name}: this is not valid Fluent:\n${entry.content}`);
    if (entry.type !== 'Message') continue;
    const message = entry as Message;
    if (texts.has(message.id.name)) throw new Error(`${name}: ${message.id.name} is defined twice`);
    const finder = new PlaceholderFinder();
    finder.visit(message);
    texts.set(message.id.name, { placeholders: finder.found });
  }
  return texts;
}

export function readCatalogs(): Map<string, Map<string, CatalogText>> {
  const folder = join(root, 'locales');
  const catalogs = new Map<string, Map<string, CatalogText>>();
  for (const file of readdirSync(folder).sort()) {
    catalogs.set(file.replace('.ftl', ''), readCatalog(readFileSync(join(folder, file), 'utf8'), file));
  }
  return catalogs;
}

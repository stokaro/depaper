/**
 * Finds out which texts the interface needs at its start, and which ones come together with a part that a
 * browser loads later, for example a page or a dialog. Nobody writes these lists: a file needs the texts that
 * it names, and those of the files that it imports.
 */

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join, posix } from 'node:path';
import type { Message } from '@fluent/syntax';
import type { Node, SourceFile } from 'typescript/ast';
import {
  isAsExpression,
  isBinaryExpression,
  isCallExpression,
  isConditionalExpression,
  isParenthesizedExpression,
  isPropertyAccessExpression,
  isStringLiteralLikeNode,
  isTemplateExpression,
  isTypeNode,
} from 'typescript/ast/is';
import type { Texts } from '../src/text/catalog.ts';
import { root, shownMessages, write } from './catalog.ts';
import { importsIn, type LaterImport, laterImportsIn, nodesOf, parse, placeIn } from './syntax.ts';

export interface TextParts {
  start: ReadonlySet<string>;
  /** The texts that the start does not have, for each file that loads later. */
  later: ReadonlyMap<string, ReadonlySet<string>>;
}

export interface NamedTexts {
  names: string[];
  /** Calls of `text()` with a name that only the browser knows, each with its line. */
  unclear: string[];
}

/** What an expression can be, without casts and parentheses. A cast hides a name from TypeScript, so it is told. */
function valuesOf(node: Node, isCast = false): { value: Node; isCast: boolean }[] {
  if (isAsExpression(node)) return valuesOf(node.expression, true);
  if (isParenthesizedExpression(node)) return valuesOf(node.expression, isCast);
  if (isConditionalExpression(node))
    return [node.whenTrue, node.whenFalse].flatMap((one) => valuesOf(one, isCast));
  if (isBinaryExpression(node) && /^(?:\?\?|\|\|)$/.test(node.operatorToken.getText()))
    return [node.left, node.right].flatMap((one) => valuesOf(one, isCast));
  return [{ value: node, isCast }];
}

/**
 * The texts that a file names, also with a name from parts such as `order-${direction}`. A word with another meaning
 * counts too if a text has the same name: a text too many costs some bytes, and a missing one would be a fault.
 */
export function namesIn(file: SourceFile, catalog: ReadonlySet<string>): NamedTexts {
  const names = new Set<string>();
  const unclear = new Set<Node>();
  const skipped = new Set(nodesOf(file).filter(isTypeNode).flatMap(nodesOf));
  /** What a template can become. One without own letters could be everything. */
  const matching = (parts: string[]) => {
    if (!/[a-z]{2}/.test(parts.join(' '))) return [];
    const form = new RegExp(`^${parts.map((part) => part.replace(/[^\w-]/g, '\\$&')).join('[a-z0-9-]+')}$`);
    return [...catalog].filter((name) => form.test(name));
  };
  const namesOf = (node: Node): string[] | undefined => {
    if (isStringLiteralLikeNode(node)) return catalog.has(node.text) ? [node.text] : [];
    if (!isTemplateExpression(node)) return undefined;
    return matching([node.head.text, ...node.templateSpans.map(({ literal }) => literal.text)]);
  };
  for (const node of nodesOf(file)) {
    if (skipped.has(node)) continue;
    for (const name of namesOf(node) ?? []) names.add(name);
    if (!isCallExpression(node) || !/(?:^|\.)text$/.test(node.expression.getText())) continue;
    const {
      arguments: [name],
    } = node;
    for (const { value, isCast } of name ? valuesOf(name) : []) {
      // The type of a variable says which names it can have. A cast takes the type of a field away.
      const isSum = isBinaryExpression(value) || (isCast && isPropertyAccessExpression(value));
      if (isSum || namesOf(value)?.length === 0) unclear.add(value);
    }
  }
  return { names: [...names], unclear: [...unclear].map((node) => placeIn(file, node)) };
}

/** Parts that load later without a fixed name. The build could not know which texts they need. */
export const unclearImportsIn = (file: SourceFile): string[] =>
  /import\s*[(.]/.test(file.text)
    ? nodesOf(file).flatMap((node) => {
        if (!isCallExpression(node)) return [];
        const called = node.expression.getText();
        const [path] = node.arguments;
        const isFixed = called === 'import' && path && isStringLiteralLikeNode(path);
        const isImport = called === 'import' || called.startsWith('import.meta.glob');
        return isImport && !isFixed ? [placeIn(file, node)] : [];
      })
    : [];

/** The place of a file below src/ without its ending, for example `documents/list-page`. */
export const partOf = (file: string): string => file.replace(/\.tsx?$/, '');

/** `file` stands below src/. The result does too, and it is empty for a package or a style. */
export const target = (file: string, path: string): string[] =>
  /^\.{1,2}\/.*\.tsx?$/.test(path) ? [posix.join(posix.dirname(file), path)] : [];

const fromDisk = (file: string) => readFileSync(join(root, 'src', file), 'utf8');

export function findParts(catalog: ReadonlySet<string>, read = fromDisk, entry = 'main.tsx'): TextParts {
  const known = new Map<string, { now: string[]; later: string[]; names: string[] }>();
  const look = (file: string) => {
    const before = known.get(file);
    if (before) return before;
    const code = parse(read(file), posix.basename(file));
    const found = {
      now: importsIn(code).flatMap((path) => target(file, path)),
      later: laterImportsIn(code).flatMap(({ path }) => target(file, path)),
      names: namesIn(code, catalog).names,
    };
    known.set(file, found);
    return found;
  };
  /** A file, and everything that has to be there before it runs. */
  const together = (file: string, found = new Set<string>()): Set<string> => {
    if (found.has(file)) return found;
    found.add(file);
    for (const other of look(file).now) together(other, found);
    return found;
  };
  const namesOf = (file: string) => [...together(file)].flatMap((one) => look(one).names);

  const start = new Set(namesOf(entry));
  const later = new Map<string, ReadonlySet<string>>();
  const waiting = [entry];
  for (let file = waiting.pop(); file; file = waiting.pop()) {
    for (const next of [...together(file)].flatMap((one) => look(one).later)) {
      if (later.has(partOf(next))) continue;
      later.set(partOf(next), new Set(namesOf(next).filter((name) => !start.has(name))));
      waiting.push(next);
    }
  }
  return { start, later };
}

/** The chosen texts in a language, and the English ones that it does not have. */
export function textsFor(names: ReadonlySet<string>, english: Message[], own: Message[] = []): Texts {
  const chosen = own.filter(({ id }) => names.has(id.name));
  const translated = new Set(chosen.map(({ id }) => id.name));
  const missing = english.filter(({ id }) => names.has(id.name) && !translated.has(id.name));
  return { own: write(chosen), english: write(missing) };
}

export interface CutTexts {
  parts: TextParts;
  languages: string[];
  /** The English texts of the start. They are in its script, so that it always has texts. */
  english: string;
  /** What the browser loads, as JSON: for each language and each part one file. */
  files: { language: string; part: string; source: string }[];
  /** Another one for each change of a file. */
  version: string;
}

/** Cuts the catalogs into parts. Without `find`, the start has all texts. */
export function cutTexts(
  sources: ReadonlyMap<string, string>,
  find: (catalog: ReadonlySet<string>) => TextParts = (start) => ({ start, later: new Map() }),
): CutTexts {
  const messages = new Map(
    [...sources].map(([language, source]) => [language, shownMessages(source, `${language}.ftl`)] as const),
  );
  const english = messages.get('en') ?? [];
  const parts = find(new Set(english.map(({ id }) => id.name)));
  const files = [...messages].flatMap(([language, all]) => {
    const own = language === 'en' ? [] : all;
    const start = { part: 'start', texts: textsFor(parts.start, [], own) };
    const later = [...parts.later].flatMap(([part, names]) =>
      names.size ? [{ part, texts: textsFor(names, english, own) }] : [],
    );
    return [...(language === 'en' ? [] : [start]), ...later].map(({ part, texts }) => ({
      language,
      part,
      source: JSON.stringify(texts),
    }));
  });
  const version = createHash('sha256').update(JSON.stringify(files)).digest('hex').slice(0, 10);
  return {
    parts,
    languages: [...messages.keys()],
    english: textsFor(parts.start, english).english,
    files,
    version,
  };
}

/**
 * Lets each `import()` of a part with own texts wait for them too. Then a part cannot appear without its texts,
 * and texts that do not arrive are the same failure as a script that does not arrive.
 */
export function waitForTexts(code: string, file: string, parts: TextParts): string | undefined {
  const isWaiting = ({ path }: LaterImport) =>
    target(file, path).some((next) => parts.later.get(partOf(next))?.size);
  const found = laterImportsIn(parse(code, posix.basename(file))).filter(isWaiting);
  if (!found.length) return undefined;
  let result = code;
  for (const { path, start, end } of found.toReversed()) {
    const part = JSON.stringify(partOf(target(file, path)[0] ?? ''));
    result = `${result.slice(0, start)}withTexts(${part}, ${result.slice(start, end)})${result.slice(end)}`;
  }
  const loader = posix.relative(posix.dirname(file), 'text/load.ts').replace(/^(?!\.)/, './');
  return `import { withTexts } from '${loader}';${result}`;
}

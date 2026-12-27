/** Finds the dialogs in the source, so that the accessibility checks miss none of them. */

import type { Expression, Node, SourceFile } from 'typescript/ast';
import {
  isCallExpression,
  isImportDeclaration,
  isJsxAttribute,
  isJsxOpeningLikeElement,
  isNamedImports,
  isPropertyAssignment,
  isStringLiteral,
} from 'typescript/ast/is';
import { nodesOf, parse } from './syntax.ts';

export interface Dialogs {
  /** The names of their titles in the catalog. */
  titles: string[];
  /** Dialogs whose title nobody can read from the source, each with its line. */
  unclear: string[];
  /** The file has a dialog or a drawer of React Aria itself, for example in a popover. */
  hasOwn: boolean;
}

/** The names that a file gives to what it imports from another file or package. */
function imported(file: SourceFile, from: RegExp, wanted: RegExp): Set<string> {
  const names = nodesOf(file).flatMap((node) => {
    if (!isImportDeclaration(node) || !isStringLiteral(node.moduleSpecifier)) return [];
    if (!from.test(node.moduleSpecifier.text)) return [];
    const list = node.importClause?.namedBindings;
    if (!list || !isNamedImports(list)) return [];
    return list.elements
      .filter(({ name, propertyName }) => wanted.test((propertyName ?? name).getText()))
      .map(({ name }) => name.getText());
  });
  return new Set(names);
}

/** One dialog for many kinds has the names in a table: `title: 'new-tag'`. */
const listedTitles = (file: SourceFile): string[] =>
  nodesOf(file).flatMap((node) =>
    isPropertyAssignment(node) && node.name.getText() === 'title' && isStringLiteral(node.initializer)
      ? [node.initializer.text]
      : [],
  );

/** The names in all calls of `text()`, or nothing if one of them is not in the source. */
function titlesIn(title: Node, file: SourceFile): string[] | undefined {
  const calls = [title, ...nodesOf(title)].filter(isCallExpression);
  const names = calls
    .filter(({ expression }) => expression.getText() === 'text')
    .map((call): Expression | undefined => call.arguments[0]);
  const found = names.flatMap((name) => (name && isStringLiteral(name) ? [name.text] : listedTitles(file)));
  return names.length && found.length ? found : undefined;
}

export function dialogsIn(code: string): Dialogs {
  const file = parse(code);
  const ours = imported(
    file,
    /\/(?:dialog|removal-question|dialog-frame)\.tsx$/,
    /^(?:Dialog|RemovalQuestion|AccountDialogFrame)$/,
  );
  const own = imported(file, /^react-aria-components$/, /^(?:Dialog|Modal|ModalOverlay)$/);
  const result: Dialogs = { titles: [], unclear: [], hasOwn: false };
  for (const element of nodesOf(file).filter(isJsxOpeningLikeElement)) {
    const name = element.tagName.getText();
    if (own.has(name)) result.hasOwn = true;
    if (!ours.has(name)) continue;
    const title = [...element.attributes.properties]
      .filter(isJsxAttribute)
      .find((attribute) => attribute.name.getText() === 'title')?.initializer;
    const titles = title && titlesIn(title, file);
    if (titles) result.titles.push(...titles);
    else result.unclear.push(`${file.text.slice(0, element.getStart()).split('\n').length}: ${name}`);
  }
  return result;
}

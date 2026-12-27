/** Reads the source of the interface with the parser of TypeScript, for the checks that look into the code. */

import type { Node, SourceFile } from 'typescript/ast';
import {
  isBinaryExpression,
  isCallExpression,
  isCaseClause,
  isConditionalExpression,
  isExportDeclaration,
  isImportDeclaration,
  isJsxAttribute,
  isJsxExpression,
  isNewExpression,
  isParenthesizedExpression,
  isPropertyAssignment,
  isStringLiteralLikeNode,
  isTemplateExpression,
  isTypeNode,
} from 'typescript/ast/is';
import { API } from 'typescript/sync';

/** The parser is a program of its own. It ends with this one. */
let parser: API | undefined;

export function parse(code: string, name = 'code.tsx'): SourceFile {
  parser ??= new API();
  return parser.createSourceFile(name, code).sourceFile;
}

/** All nodes below this one, in the order of the source. */
export function nodesOf(node: Node): Node[] {
  return [...node.childrenIter()].flatMap((child) => [child, ...nodesOf(child)]);
}

/** The line of a node with its source, for a message. */
export const placeIn = (file: SourceFile, node: Node): string =>
  `${file.text.slice(0, node.getStart()).split('\n').length}: ${node.getText()}`;

/** The value of a literal in quotes. */
const quoted = (node: Node | undefined): string[] =>
  node && isStringLiteralLikeNode(node) ? [node.text] : [];

/** What a file loads together with itself. The names of types are gone when a browser runs the code. */
export const importsIn = (file: SourceFile): string[] =>
  [...file.statements].flatMap((node) => {
    if (!isImportDeclaration(node) && !isExportDeclaration(node)) return [];
    return /^(?:import|export)\s+type\s/.test(node.getText()) ? [] : quoted(node.moduleSpecifier);
  });

export interface LaterImport {
  path: string;
  start: number;
  end: number;
}

/** What a file loads later, with `import()`. */
export const laterImportsIn = (file: SourceFile): LaterImport[] =>
  file.text.includes('import(')
    ? nodesOf(file).flatMap((node) => {
        if (!isCallExpression(node) || node.expression.getText() !== 'import') return [];
        return quoted(node.arguments[0]).map((path) => ({
          path,
          start: node.getStart(),
          end: node.getEnd(),
        }));
      })
    : [];

/** Where a literal stands. A comparison, an import or a type is no place for a text. */
export type Place = { kind: 'attribute' | 'property'; name: string } | { kind: 'child' | 'other' };

export interface Literal {
  /** The words, without the values between them. */
  words: string;
  source: string;
  line: number;
  place: Place;
}

/** `key === 'Escape'` and `types.includes('Files')` ask for the name of something. */
const isQuestion = (node: Node) =>
  isCaseClause(node) ||
  (isBinaryExpression(node) && /^[!=]==?$/.test(node.operatorToken.getText())) ||
  (isCallExpression(node) && node.expression.getText().endsWith('.includes'));

/** An error for the console is for developers. */
const isForDevelopers = (node: Node) =>
  (isNewExpression(node) || isCallExpression(node)) && /Error$|^console\./.test(node.expression.getText());

/** `skipped` are names of attributes and properties without a text in them, such as `style`. */
export function literalsIn(file: SourceFile, skipped: RegExp): Literal[] {
  const found: Literal[] = [];
  const add = (node: Node, words: string, place: Place) => {
    const line = file.text.slice(0, node.getStart()).split('\n').length;
    found.push({ words: words.trim(), source: node.getText(), line, place });
  };
  const look = (node: Node, place: Place): void => {
    if (isImportDeclaration(node) || isExportDeclaration(node) || isTypeNode(node) || isForDevelopers(node))
      return;
    if (isStringLiteralLikeNode(node)) add(node, node.text, place);
    else if (isTemplateExpression(node)) {
      const parts = node.templateSpans.map(({ literal }) => literal.text);
      add(node, [node.head.text, ...parts].join(' '), place);
      for (const { expression } of node.templateSpans) look(expression, { kind: 'other' });
    } else if (isJsxAttribute(node) || isPropertyAssignment(node)) {
      const name = node.name.getText().replace(/['"]/g, '');
      const kind = isJsxAttribute(node) ? 'attribute' : 'property';
      if (node.initializer && !skipped.test(name)) look(node.initializer, { kind, name });
    } else {
      for (const child of node.childrenIter())
        if (!isQuestion(node) || !isStringLiteralLikeNode(child)) look(child, placeOf(node, place));
    }
  };
  look(file, { kind: 'other' });
  return found;
}

/** The place of what is inside of a node. A condition or a bracket around a text changes nothing. */
function placeOf(node: Node, place: Place): Place {
  if (isJsxExpression(node)) return place.kind === 'attribute' ? place : { kind: 'child' };
  const isAround =
    isBinaryExpression(node) || isConditionalExpression(node) || isParenthesizedExpression(node);
  return isAround ? place : { kind: 'other' };
}

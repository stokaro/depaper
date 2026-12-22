/**
 * Two languages for tests, made from the English texts. en-XA has marked and
 * longer texts, so that a text outside the catalog or a cut-off text is easy to
 * see. ar-XB shows the English letters from right to left.
 */

import { parse, serialize, type TextElement, Transformer } from '@fluent/syntax';

const marked: Record<string, string> = Object.fromEntries(
  [...'áƀçðéƒĝĥîĵķļɱñóþɋŕšţûṽŵẋýž'].map((letter, index) => [String.fromCharCode(97 + index), letter]),
);

class TextChanger extends Transformer {
  private readonly change: (text: string) => string;

  constructor(change: (text: string) => string) {
    super();
    this.change = change;
  }

  override visitTextElement(node: TextElement): TextElement {
    node.value = node.value.replace(/\S+/g, this.change);
    return node;
  }
}

function changed(source: string, change: (text: string) => string): string {
  const resource = parse(source, {});
  new TextChanger(change).visit(resource);
  return serialize(resource, {});
}

export function createTestLanguages(english: string): Record<string, string> {
  const longer = (word: string) => {
    const letters = word.replace(/[a-z]/g, (letter) => marked[letter] ?? letter);
    return `${letters}${'~'.repeat(Math.floor(word.length / 3))}`;
  };
  return {
    'en-XA': changed(english, longer),
    'ar-XB': changed(english, (word) => `\u202e${word}\u202c`),
  };
}

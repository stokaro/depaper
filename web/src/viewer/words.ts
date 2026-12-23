/** Marks beyond this number would make the page slow, and nobody looks at so many. */
const mostMarks = 1000;

interface Piece {
  part: string;
  isFound: boolean;
  /** The place in the text. */
  start: number;
}

/** Cuts a text at the words, without regard to case. */
export function splitAtWords(text: string, words: string[]): Piece[] {
  const patterns = words
    .filter(Boolean)
    // "bills" wins over "bill" if both are wanted.
    .sort((one, other) => other.length - one.length)
    .map((word) => word.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&'));
  const pieces: Piece[] = [];
  let end = 0;
  const add = (to: number, isFound: boolean) => {
    if (to > end) pieces.push({ part: text.slice(end, to), isFound, start: end });
    end = to;
  };
  if (patterns.length) {
    for (const match of text.matchAll(new RegExp(patterns.join('|'), 'giu'))) {
      if (pieces.length >= 2 * mostMarks) break;
      add(match.index, false);
      add(match.index + match[0].length, true);
    }
  }
  add(text.length, false);
  return pieces;
}

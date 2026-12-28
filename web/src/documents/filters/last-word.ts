import { simple } from '../../parts/match.ts';

/** From so many characters on, a word is worth a question. */
const least = 2;

/** The end of a text after the last sign or space. It is empty when the user has finished a word. */
export const lastWord = (text: string): string => /[\p{L}\p{M}\p{N}]*$/u.exec(text)?.[0] ?? '';

/** The beginning to complete, or nothing if it is too short. */
export function wordToAsk(text: string): string {
  const word = lastWord(text);
  return [...word].length < least ? '' : word;
}

/** Letters that the search index folds even after Unicode normalization. */
const letters: Record<string, string> = {
  æ: 'ae',
  œ: 'oe',
  þ: 'th',
  ø: 'o',
  ł: 'l',
  đ: 'd',
  ð: 'd',
  ħ: 'h',
  ı: 'i',
  ς: 'σ',
};
const plain = (word: string) => simple(word).replace(/[æœþøłđðħıς]/gu, (letter) => letters[letter] ?? letter);

/** Whether the word of the server goes on after the typed beginning. */
export function isLonger(word: string, beginning: string, isCurrent = false): boolean {
  const start = plain(beginning);
  // Only an older answer needs a prefix check. The index knows the spelling of the current word.
  return word !== start && word !== beginning && (isCurrent || plain(word).startsWith(start));
}

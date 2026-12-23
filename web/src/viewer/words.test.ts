import { describe, expect, it } from 'vitest';
import { splitAtWords } from './words.ts';

const found = (text: string, words: string[]) =>
  splitAtWords(text, words)
    .filter(({ isFound }) => isFound)
    .map(({ part }) => part);

describe('words in a text', () => {
  it('are found without regard to case, the longest first', () => {
    expect(found('Bill, bills and GRÜSSE', ['bill', 'bills', 'grüsse'])).toEqual(['Bill', 'bills', 'GRÜSSE']);
  });

  it('are texts and no patterns', () => {
    expect(found('a.b axb 12-3 [x] $5 a/b', ['a.b', '2-3', '[x]', '$5', 'a/b', '(', '\\'])).toEqual([
      'a.b',
      '2-3',
      '[x]',
      '$5',
      'a/b',
    ]);
  });

  it('leave the text as it is', () => {
    const text = 'one two one';
    expect(splitAtWords(text, ['', 'one']).map(({ part }) => part)).toEqual(['one', ' two ', 'one']);
    expect(splitAtWords(text, [])).toEqual([{ part: text, isFound: false, start: 0 }]);
    expect(splitAtWords('', ['one'])).toEqual([]);
  });

  it('are not marked without end', () => {
    const pieces = splitAtWords('a '.repeat(50_000), ['a']);
    expect(pieces.length).toBeLessThan(2100);
    expect(pieces.map(({ part }) => part).join('')).toHaveLength(100_000);
  });
});

import { describe, expect, it } from 'vitest';
import { isLonger, lastWord, wordToAsk } from './last-word.ts';

describe('the last word', () => {
  it.each([
    ['tax inv', 'inv'],
    ['title:inv', 'inv'],
    ['(tax OR inv', 'inv'],
    ['"tax inv', 'inv'],
    ['Müll', 'Müll'],
    ['Mu\u0308ll', 'Mu\u0308ll'],
    ['tax ', ''],
    ['inv*', ''],
    ['', ''],
  ])('of %j is %j', (text, word) => expect(lastWord(text)).toBe(word));

  it('is asked for from two characters on', () => {
    expect(wordToAsk('tax i')).toBe('');
    expect(wordToAsk('tax in')).toBe('in');
    expect(wordToAsk('𠮷')).toBe('');
  });
});

describe('a word of the server', () => {
  it('goes on after the beginning, whatever its capitals and accents are', () => {
    expect(isLonger('muller', 'Mül')).toBe(true);
    expect(isLonger('invoice', 'INV')).toBe(true);
    expect(isLonger('strasse', 'Straß')).toBe(true);
    expect(isLonger('oresund', 'Ør')).toBe(true);
    expect(isLonger('lodz', 'Łó')).toBe(true);
    expect(isLonger('invoice', 'ｉｎ')).toBe(true);
    expect(isLonger('strasse', 'Straße')).toBe(false);
  });
  it('is of no use if it is typed already, or if it belongs to an older question', () => {
    expect(isLonger('invoice', 'Invoice')).toBe(false);
    expect(isLonger('invoice', 'invi')).toBe(false);
  });
});

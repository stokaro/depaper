import { describe, expect, it } from 'vitest';
import { placeOfDifference } from './difference.ts';

const words = 'the same words again and again '.repeat(40);

describe('the place of a difference', () => {
  it('is the whole text when the text is short', () => {
    expect(placeOfDifference('Rental agreement', 'Rental')).toBe('Rental agreement');
  });

  it('is in the middle of a long text, with whole words before it', () => {
    const shown = placeOfDifference(`${words}an old word ${words}`, `${words}a new word ${words}`);
    expect(shown).toMatch(/^…\S.* an old word .*…$/);
    expect(shown.length).toBeLessThanOrEqual(202);
    expect(words).toContain(shown.slice(1, 20));
  });

  it('is the beginning when the texts have nothing in common', () => {
    expect(placeOfDifference(words, 'Something else')).toBe(`${words.slice(0, 200)}…`);
  });

  it('is the end when the other text goes on', () => {
    expect(placeOfDifference(words, `${words}and more`)).toMatch(/^….*again $/);
  });

  it('is found without spaces too', () => {
    const long = '長'.repeat(500);
    expect(placeOfDifference(`${long}文${long}`, `${long}字${long}`)).toMatch(/^…長{40}文長+…$/);
  });
});

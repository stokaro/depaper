import { describe, expect, it } from 'vitest';
import { numberSigns, plainNumber, readNumber, writeNumber } from './typed-number.ts';

const read = (typed: string, language: string) => readNumber(typed, numberSigns([language]));

describe('a typed number', () => {
  it.each([
    ['99,9', '99.9'],
    ['-5', '-5'],
    ['−5,25', '-5.25'],
    ['- 5', '-5'],
    ['1.234', '1234'],
    ['1.234.567,8', '1234567.8'],
    ['1234567,8', '1234567.8'],
    ['1 234,5', '1234.5'],
    ['1\u202f234,5', '1234.5'],
    ["1'234,5", '1234.5'],
    [',5', '0.5'],
    ['5,', '5'],
    ['007', '7'],
    ['-0', '0'],
    ['-0,00', '0.00'],
    ['٩٩,٩', '99.9'],
  ])('%s is %s in German', (typed, expected) => {
    expect(read(typed, 'de-DE')).toBe(expected);
  });

  it.each([
    ['99.9', '99.9'],
    ['1,234.50', '1234.50'],
    ['1234', '1234'],
  ])('%s is %s in English', (typed, expected) => {
    expect(read(typed, 'en-US')).toBe(expected);
  });

  it('has the signs of Arabic and Persian', () => {
    expect(read('١٬٢٣٤٫٥', 'ar-EG')).toBe('1234.5');
    expect(read('۱۲۳۴٫۵', 'fa-IR')).toBe('1234.5');
  });

  it.each([
    ['', 'de-DE'],
    ['-', 'de-DE'],
    [',', 'de-DE'],
    ['abc', 'de-DE'],
    ['5 EUR', 'de-DE'],
    ['1e5', 'de-DE'],
    ['5-', 'de-DE'],
    ['1,2,3', 'de-DE'],
    // Is it 99.9 or 999? Only the user knows.
    ['99.9', 'de-DE'],
    ['1.23', 'de-DE'],
    ['1.2345', 'de-DE'],
    ['1.234 567', 'de-DE'],
    ['99,9', 'en-US'],
    ['1,23', 'en-US'],
    ['1,234,5', 'en-US'],
    ['12,34,567', 'en-US'],
    ['1.2.3', 'en-US'],
    ['.1,234', 'en-US'],
  ])('%j says nothing clear in %s', (typed, language) => {
    expect(read(typed, language)).toBeUndefined();
  });

  it('is written with the sign that the user types', () => {
    expect(writeNumber('-1234.5', numberSigns(['de-DE']))).toBe('-1234,5');
    expect(writeNumber('-1234.5', numberSigns(['en-US']))).toBe('-1234.5');
  });

  it('has all its digits', () => {
    expect(plainNumber(1e21)).toBe('1000000000000000000000');
    expect(plainNumber(-1.5e-7)).toBe('-0.00000015');
    expect(plainNumber(0.1)).toBe('0.1');
  });
});

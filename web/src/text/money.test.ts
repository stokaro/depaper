import { describe, expect, it } from 'vitest';
import { currencyOf, isCurrency, readAmount, readTypedAmount, typedCurrency, writeAmount } from './money.ts';
import { numberSigns } from './typed-number.ts';

const german = numberSigns(['de-DE']);

describe('an amount', () => {
  it('is stored with a point and two decimals', () => {
    const { number = '' } = readTypedAmount('99,9', german);
    expect(writeAmount({ currency: 'EUR', number })).toBe('EUR99.90');
    expect(readTypedAmount('-5', german)).toEqual({ number: '-5.00' });
    expect(readTypedAmount('12.345.678.901.234.567,89', german)).toEqual({ number: '12345678901234567.89' });
  });

  it.each(['1,234.567 EUR', '12.345', 'eur5', 'twelve', ''])(
    'that is stored as %j has no guess',
    (stored) => {
      expect(readAmount(stored)).toBeUndefined();
    },
  );

  it.each([
    ['eur', 'EUR', true],
    ['euro', 'EURO', false],
    ['us$', 'US$', false],
    ['groß', 'GROß', false],
    ['e u', 'E U', false],
  ])('keeps the currency %j as typed, in capital letters', (typed, shown, isRight) => {
    expect(typedCurrency(typed)).toBe(shown);
    expect(isCurrency(typedCurrency(typed))).toBe(isRight);
  });

  it('is never rounded or guessed', () => {
    expect(readTypedAmount('1,234', german)).toEqual({ isTooExact: true });
    expect(readTypedAmount('99.9', german)).toEqual({});
    expect(readTypedAmount('5 €', german)).toEqual({});
  });

  it.each([
    ['EUR99.90', 'EUR', '99.90'],
    ['USD-12.5', 'USD', '-12.50'],
    ['11.1', '', '11.10'],
    ['7', '', '7.00'],
    ['.5', '', '0.50'],
    ['5.', '', '5.00'],
    ['+5', '', '5.00'],
    [' -5.25 ', '', '-5.25'],
  ])('that is stored as %j can be read', (stored, currency, number) => {
    expect(readAmount(stored)).toEqual({ currency, number });
  });

  it('can be missing', () => {
    expect(readAmount('')).toBeUndefined();
    expect(readAmount('nothing')).toBeUndefined();
  });

  it('begins with the currency of the language', () => {
    expect(['de-de', 'en-us', 'en-gb', 'de-CH', 'ja-jp', 'pt-br'].map(currencyOf)).toEqual([
      'EUR',
      'USD',
      'GBP',
      'CHF',
      'JPY',
      'BRL',
    ]);
    expect(currencyOf('en-AQ')).toBe('');
  });

  it('has a currency of three letters', () => {
    expect(['EUR', 'EU', 'eur', 'E1R', ''].map(isCurrency)).toEqual([true, false, false, false, false]);
  });
});

/** Amounts of money. The API has one text for the currency and the number, for example `EUR99.90`. */

import { type NumberSigns, readNumber } from './typed-number.ts';

export interface Amount {
  /** Three capital letters. It is empty in an old value that has only a number. */
  currency: string;
  /** With a point and two decimals. */
  number: string;
}

const twoDecimals = (number: string): string => {
  const [whole = '', rest = ''] = number.split('.');
  return `${whole}.${rest.padEnd(2, '0')}`;
};

/** Reads a stored value. An older one can have one decimal or none, or no currency. */
export function readAmount(stored: string): Amount | undefined {
  const [, currency = '', sign = '', whole = '', rest = ''] =
    /^\s*([A-Z]{3})?([-+]?)(\d*)\.?(\d{0,2})\s*$/.exec(stored) ?? [];
  if (!whole && !rest) return undefined;
  return { currency, number: twoDecimals(`${sign === '-' ? '-' : ''}${whole || '0'}.${rest}`) };
}

export const writeAmount = ({ currency, number }: Amount): string => currency + number;

/** A currency as somebody types it. Only the case changes, so that nothing goes away without a word. */
export const typedCurrency = (typed: string): string =>
  typed.replace(/[a-z]+/g, (letters) => letters.toUpperCase());

export const isCurrency = (text: string): boolean => /^[A-Z]{3}$/.test(text);

/** The number that a user has typed, or what is wrong with it. More than two decimals would need rounding. */
export function readTypedAmount(typed: string, signs: NumberSigns): { number?: string; isTooExact?: true } {
  const number = readNumber(typed, signs);
  if (number === undefined) return {};
  const rest = number.split('.')[1] ?? '';
  return rest.length > 2 ? { isTooExact: true } : { number: twoDecimals(number) };
}

const regions: Record<string, string> = {
  AED: 'AE',
  AUD: 'AU',
  BRL: 'BR',
  BYN: 'BY',
  CAD: 'CA',
  CHF: 'CH LI',
  CNY: 'CN',
  CZK: 'CZ',
  DKK: 'DK',
  EGP: 'EG',
  EUR: 'AT BE BG CY DE EE ES FI FR GR HR IE IT LT LU LV MT NL PT SI SK',
  GBP: 'GB',
  HKD: 'HK',
  HUF: 'HU',
  IDR: 'ID',
  ILS: 'IL',
  INR: 'IN',
  IRR: 'IR',
  ISK: 'IS',
  JPY: 'JP',
  KRW: 'KR',
  MXN: 'MX',
  NOK: 'NO',
  NZD: 'NZ',
  PLN: 'PL',
  RON: 'RO',
  RSD: 'RS',
  RUB: 'RU',
  SAR: 'SA',
  SEK: 'SE',
  SGD: 'SG',
  TRY: 'TR',
  TWD: 'TW',
  UAH: 'UA',
  USD: 'US',
  VND: 'VN',
  ZAR: 'ZA',
};

/** The currency where most people with this language live, or nothing for a region that is not in the list. */
export function currencyOf(code: string): string {
  const { region } = new Intl.Locale(code).maximize();
  const found = Object.entries(regions).find(([, list]) => region && list.split(' ').includes(region));
  return found?.[0] ?? '';
}

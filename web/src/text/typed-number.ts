/** Numbers as a user types them: with the signs of the language, and with nothing that needs a guess. */

import { plainDigits } from './typed-date.ts';

export interface NumberSigns {
  /** Between the whole part and the rest, for example `,` in German. */
  decimal: string;
  /** Between groups of three digits. It can be a space. */
  group: string;
}

const known = new Map<string, NumberSigns>();

export function numberSigns(codes: string[]): NumberSigns {
  const key = codes.join();
  const found = known.get(key);
  if (found) return found;
  // The digits of the browser do not matter here, only the signs between them.
  const parts = new Intl.NumberFormat(codes, { useGrouping: true }).formatToParts(-1234567.5);
  const sign = (wanted: string, other: string) => parts.find(({ type }) => type === wanted)?.value ?? other;
  const signs = { decimal: sign('decimal', '.'), group: sign('group', ' ') };
  known.set(key, signs);
  return signs;
}

/** Nobody sees these marks. A browser adds them to numbers in a text from right to left. */
const marks = /[\u061c\u200e\u200f\u2066-\u2069]/g;

/** The digits of `1.234.567`. The groups have three digits and one sign between them. */
function wholeDigits(text: string, group: string): string | undefined {
  if (/^\d*$/.test(text)) return text;
  const sign = /\D/.exec(text)?.[0] ?? '';
  // Spaces and apostrophes stand only between groups, so they are clear in each language.
  if (sign !== group && !/[\s'’]/.test(sign)) return undefined;
  const [first = '', ...others] = text.split(sign);
  const isRight = /^\d{1,3}$/.test(first) && others.every((part) => /^\d{3}$/.test(part));
  return isRight ? first + others.join('') : undefined;
}

/**
 * Reads a number and gives it back in the form of the API, for example `-1234.5`. Nothing comes back if the
 * text is no number in this language: `99.9` is none in German, because the point stands between groups of
 * three digits there. The user then says what is meant.
 */
export function readNumber(typed: string, { decimal, group }: NumberSigns): string | undefined {
  const text = plainDigits(typed.replace(marks, '').trim());
  const amount = text.replace(/^[-−–]\s*/, '');
  const [before = '', rest = '', ...more] = amount.split(decimal);
  const whole = wholeDigits(before, group);
  if (whole === undefined || more.length || !/^\d*$/.test(rest) || !(whole || rest)) return undefined;
  const digits = whole.replace(/^0+(?=\d)/, '') || '0';
  const number = rest ? `${digits}.${rest}` : digits;
  return amount !== text && /[1-9]/.test(number) ? `-${number}` : number;
}

/** Writes a number of the API in the form that the user types, without groups. */
export const writeNumber = (number: string, { decimal }: NumberSigns): string => number.replace('.', decimal);

/** All digits of a number. JavaScript would write a large one as `1e+21`. */
export const plainNumber = (number: number): string =>
  String(number).includes('e')
    ? number.toLocaleString('en-US', { useGrouping: false, maximumFractionDigits: 100 })
    : String(number);

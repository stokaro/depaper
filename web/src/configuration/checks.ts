import { isUnclear } from '../parts/unclear.ts';
import type { MessageId, Translate } from '../text/catalog.ts';
import { type Form, type Setting, settings } from './table.ts';

/** What the server shows in place of a secret, and what it takes for "no change". */
export const isMask = (value: unknown): boolean => typeof value === 'string' && /^\*+$/.test(value);

const examples = { options: '{"deskew": true}', mapping: '{"TAG:(.*)": "\\\\g<1>"}' } as const;

function problemOfJson(typed: string, form: 'options' | 'mapping'): MessageId | undefined {
  let read: unknown;
  try {
    read = JSON.parse(typed);
  } catch {
    return 'config-json-wrong';
  }
  if (typeof read !== 'object' || read === null || Array.isArray(read)) return 'config-json-object';
  const hasOnlyTexts = Object.values(read).every((value) => typeof value === 'string');
  return form === 'mapping' && !hasOnlyTexts ? 'config-json-texts' : undefined;
}

/**
 * What is wrong with an entry, as far as the page can say it. The server checks each value again, and it knows
 * more, for example the codes of languages.
 */
export function problemOf(
  name: Setting,
  value: unknown,
  { text, number }: { text: Translate; number: (value: number) => string },
): string | undefined {
  const entry: Form = settings[name];
  // The field itself says what is wrong with a text that is no number.
  if (value === null || isUnclear(value)) return undefined;
  if (entry.form === 'number') {
    const { first, last = Number.POSITIVE_INFINITY } = entry;
    if (Number(value) >= first && Number(value) <= last) return undefined;
    if (Number.isFinite(last)) return text('config-between', { first: number(first), last: number(last) });
    return text('config-from', { first: number(first) });
  }
  if (entry.form === 'options' || entry.form === 'mapping') {
    const problem = problemOfJson(String(value), entry.form);
    return problem && text(problem, { example: examples[entry.form] });
  }
  return undefined;
}

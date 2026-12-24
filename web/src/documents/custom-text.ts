/** The values of custom fields in words, for lists and messages. */

import type { CustomField, CustomValue } from '../api/client.ts';
import type { MessageId, Translate } from '../text/catalog.ts';
import type { Formats } from '../text/formats.ts';
import { readAmount } from '../text/money.ts';

export const typeNames = {
  string: 'type-text',
  longtext: 'type-long-text',
  url: 'type-link',
  date: 'type-date',
  boolean: 'type-yes-no',
  integer: 'type-whole-number',
  float: 'type-number',
  monetary: 'type-money',
  documentlink: 'type-documents',
  select: 'type-choice',
} as const satisfies Record<CustomField['data_type'], MessageId>;

/** A long text has a whole field on the page of the document. A list shows how it begins. */
const longestStart = 20;

function startOf(text: string): string {
  // One sign can have two places in a text.
  const signs = [...text.replace(/\s+/g, ' ').trim()];
  return signs.length > longestStart ? `${signs.slice(0, longestStart).join('')}…` : signs.join('');
}

/** What stands in a list for a value, or nothing if there is no value. */
export function customText(
  { data_type, extra_data }: Pick<CustomField, 'data_type' | 'extra_data'>,
  value: CustomValue | undefined,
  { text, dates }: { text: Translate; dates: Formats },
): string | undefined {
  if (value == null || value === '') return undefined;
  if (Array.isArray(value))
    return value.length ? text('linked-documents', { count: value.length }) : undefined;
  if (typeof value === 'boolean') return text(value ? 'yes' : 'no');
  // An integer can be a year or the number of a contract, so it has no signs between its digits.
  if (typeof value === 'number')
    return dates.number(value, { useGrouping: false, maximumFractionDigits: 20 });
  switch (data_type) {
    case 'date':
      return dates.day(value);
    case 'monetary': {
      const amount = readAmount(value);
      return amount ? dates.money(amount) : value;
    }
    case 'longtext':
      return startOf(value);
    case 'select':
      return extra_data?.select_options?.find(({ id }) => id === value)?.label ?? text('option-unknown');
    default:
      return value;
  }
}

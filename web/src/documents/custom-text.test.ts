import { describe, expect, it } from 'vitest';
import type { CustomField, CustomValue } from '../api/client.ts';
import { createLanguage } from '../text/catalog.ts';
import { createFormats } from '../text/formats.ts';
import { customText } from './custom-text.ts';

const words = (
  code: string,
  data_type: CustomField['data_type'],
  value: CustomValue | undefined,
  extra_data: CustomField['extra_data'] = null,
) => {
  const language = createLanguage(code);
  const dates = createFormats(language, '', 'medium');
  return customText({ data_type, extra_data }, value, { text: language.text, dates })
    ?.replace(/\s/g, ' ')
    .replace(/[\u2068\u2069]/g, '');
};

describe('a custom field in a list', () => {
  it.each([null, undefined, '', []])('has no words for %j', (value) => {
    expect(words('en-us', 'string', value)).toBeUndefined();
  });

  it.each<[string, CustomField['data_type'], CustomValue, string]>([
    ['en-us', 'string', 'Contract 7', 'Contract 7'],
    ['en-us', 'longtext', 'The first line\nand the second line', 'The first line and t…'],
    ['en-us', 'longtext', 'Twenty signs are ok.', 'Twenty signs are ok.'],
    ['en-us', 'longtext', '👍'.repeat(21), `${'👍'.repeat(20)}…`],
    ['en-us', 'date', '9999-12-31', 'Dec 31, 9999'],
    ['de-de', 'date', '2026-03-04', '04.03.2026'],
    ['en-us', 'boolean', false, 'No'],
    ['en-us', 'boolean', true, 'Yes'],
    ['en-us', 'integer', 2026, '2026'],
    ['de-de', 'integer', -12, '-12'],
    ['de-de', 'float', 1234.5678, '1234,5678'],
    ['en-us', 'monetary', 'EUR1234.50', '€1,234.50'],
    ['de-de', 'monetary', 'EUR99.90', '99,90 €'],
    ['de-de', 'monetary', 'USD-5.00', '-5,00 $'],
    ['de-de', 'monetary', '12.5', '12,50'],
    ['en-us', 'monetary', 'EUR9007199254740993.01', '€9,007,199,254,740,993.01'],
    ['en-us', 'monetary', 'JPY100.50', '¥100.50'],
    ['en-us', 'monetary', 'much', 'much'],
    ['en-us', 'url', 'https://example.test/a', 'https://example.test/a'],
    ['en-us', 'documentlink', [3, 4], '2 linked documents'],
  ])('in %s, %s %j is %s', (code, type, value, expected) => {
    expect(words(code, type, value)).toBe(expected);
  });

  it('has the name of a choice, also when the choice is gone', () => {
    const extra = { select_options: [{ id: 'a1', label: 'Paid' }] } as CustomField['extra_data'];
    expect(words('en-us', 'select', 'a1', extra)).toBe('Paid');
    expect(words('en-us', 'select', 'b2', extra)).toBe('Unknown choice');
  });
});

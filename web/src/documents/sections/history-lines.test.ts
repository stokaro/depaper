import { describe, expect, it } from 'vitest';
import { createLanguage } from '../../text/catalog.ts';
import { createFormats } from '../../text/formats.ts';
import type { Names } from '../names.ts';
import { kindOf, linesOf, shorten } from './history-lines.ts';

const named = (id: number, name: string) => new Map([[id, { id, name }]]);
const names: Names = {
  correspondent: named(1, 'Bank'),
  document_type: null,
  storage_path: undefined,
  tag: new Map([[3, { id: 3, name: 'Tax', color: '', text_color: '', parent: null, is_inbox_tag: false }]]),
  owner: named(2, 'Anna Example'),
};
const version = {
  id: 7,
  is_root: false,
  version_index: 1,
  version_label: 'signed',
  added: '2026-01-02T03:04:05Z',
  checksum: '',
  mime_type: 'application/pdf',
  has_archive_version: false,
};

/** Each line as `name: value (before)`, without the marks for the writing direction. */
const read = (changes: Record<string, unknown>, known: Partial<Names> = {}, code = 'en-us') => {
  const language = createLanguage(code);
  const dates = createFormats(language, '', 'medium');
  const context = { text: language.text, dates, names: { ...names, ...known }, versions: [version] };
  return linesOf({ changes }, context).map(({ name, value, before }) =>
    `${name}${value === undefined ? '' : `: ${value}`}${before === undefined ? '' : ` (${before})`}`
      .replace(/[\u2068\u2069]/g, '')
      .replace(/\s/g, ' '),
  );
};

/** More than any other line shows. */
const manyAddresses = Array.from({ length: 50 }, (_, index) => `reader-${index}@example.org`).join(', ');

describe('a change in the history', () => {
  it.each<[string, Record<string, unknown>, string[]]>([
    ['a text', { title: ['Letter', 'Invoice'] }, ['Title: Invoice (Letter)']],
    ['a new value', { title: ['None', 'Invoice'] }, ['Title: Invoice']],
    ['an empty value', { title: ['Letter', 'None'] }, ['Title: No value (Letter)']],
    [
      'several fields',
      { title: ['a', 'b'], archive_serial_number: ['None', '7'] },
      ['Title: b (a)', 'Archive serial number: 7'],
    ],
    ['a known name', { correspondent: ['None', '1'] }, ['Correspondent: Bank']],
    ['a private name', { correspondent: ['1', '5'] }, ['Correspondent: Gone or private (ID 5) (Bank)']],
    ['a kind without a right', { document_type: [null, 4] }, ['Document type: Gone or private (ID 4)']],
    ['names on their way', { storage_path: ['None', '4'] }, ['Storage path: …']],
    ['an owner', { owner: ['None', '2'] }, ['Owner: Anna Example']],
    ['a day', { created: ['2024-03-31', '2024-04-01'] }, ['Date: Apr 1, 2024 (Mar 31, 2024)']],
    ['a day with a time', { created: ['None', '2024-03-31 23:12:05.286817+00:00'] }, ['Date: Mar 31, 2024']],
    [
      'new tags',
      { tags: { type: 'm2m', operation: 'add', objects: ['Tax', 'Bank'] } },
      ['Tags added: Tax, Bank'],
    ],
    [
      'tags with private ones',
      { tags: { type: 'm2m', operation: 'delete', objects: ['Tax'], hidden: 1 } },
      ['Tags removed: Tax, 1 private or deleted tag'],
    ],
    [
      'only private tags',
      { tags: { type: 'm2m', operation: 'add', objects: [], hidden: 2 } },
      ['Tags added: 2 private or deleted tags'],
    ],
    ['tags by their IDs', { tags: [[3], [3, 8]] }, ['Tags added: 1 private tag']],
    ['the same tags', { tags: [[3], [3]] }, []],
    [
      'a custom field',
      { custom_fields: { type: 'custom_field', field: 'Link', value: 'https://example.test/a:b' } },
      ['Link: https://example.test/a:b'],
    ],
    [
      'a custom field without a value',
      { custom_fields: { type: 'custom_field', field: 'Link', value: null } },
      ['Link: No value'],
    ],
    [
      'a private custom field',
      { custom_fields: { type: 'custom_field', field: '', value: '' } },
      ['A private custom field'],
    ],
    ['a new note', { 'Note Added': ['None', 4] }, ['Note added']],
    ['a deleted note', { 'Note Deleted': [4, 'None'] }, ['Note deleted']],
    [
      'a mail with the document',
      { 'Email Sent': ['None', manyAddresses] },
      [`Sent by e-mail to: ${manyAddresses}`],
    ],
    ['a new share link', { 'Share Link Added': ['None', 4] }, ['Share link created']],
    ['a deleted share link', { 'Share Link Deleted': [4, 'None'] }, ['Share link deleted']],
    ['a new version', { 'Version Added': ['None', 7] }, ['Version added: signed']],
    ['a version that is gone', { 'Version Added': ['None', 9] }, ['Version added']],
    ['the name of a version', { 'Version Label': ['old', null] }, ['Name of a version: No value (old)']],
    [
      'documents that became versions',
      { 'Merged As Versions': ['None', [24, 25]] },
      ['2 documents became versions of this one'],
    ],
    ['a field that nobody knows', { something: ['a', { b: 1 }] }, ['something: {"b":1} (a)']],
    [
      'a new document of an old installation',
      {
        id: ['None', '7'],
        title: ['None', 'Letter'],
        notes: ['None', 'documents.Note.None'],
        owner: ['None', 'None'],
        page_count: ['None', '2'],
      },
      ['Title: Letter', 'Pages: 2'],
    ],
  ])('has words for %s', (_, changes, expected) => expect(read(changes)).toEqual(expected));

  it('has times in the zone of the reader', () => {
    const [line] = read({ added: ['None', '2026-12-22 12:11:35.689774'] });
    const expected = createFormats(createLanguage('en-us'), '', 'medium').time('2026-12-22T12:11:35Z');
    expect(line).toBe(`Added: ${expected.replace(/\s/g, ' ')}`);
  });

  it('writes a day in the way of the reader', () => {
    expect(read({ created: ['None', '2024-03-31'] }, {}, 'de-de')).toEqual(['Date: 31.03.2024']);
  });

  it('has a kind', () => {
    expect(kindOf({ action: 'create', changes: { title: ['None', 'a'] } })).toBe('history-created');
    expect(kindOf({ action: 'create', changes: { custom_fields: {} } })).toBe('history-changed');
    expect(kindOf({ action: 'update', changes: {} })).toBe('history-changed');
  });
});

it('shortens a long text to 100 signs', () => {
  expect(shorten('a'.repeat(100))).toBe('a'.repeat(100));
  expect(shorten('👍'.repeat(101))).toBe(`${'👍'.repeat(100)}…`);
  expect(shorten(' a\n\n  b ')).toBe('a b');
  expect(shorten('word '.repeat(1_000_000))).toHaveLength(100);
});

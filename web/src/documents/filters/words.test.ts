import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { documentParameters } from '../../api/parameters.ts';
import { createLanguage } from '../../text/catalog.ts';
import { createFormats } from '../../text/formats.ts';
import type { Names } from '../names.ts';
import { wordsOf } from './words.ts';

const dates = {
  day: (date: string) => `the day ${date}`,
  time: (time: string | number) => `the time ${time}`,
};
const names = {
  owner: new Map([[2, { id: 2, name: 'Berta' }]]),
  tag: new Map([[3, { id: 3, name: 'Tax' }]]),
  correspondent: null,
} as unknown as Names;
const words = (name: string, value: string, code = 'en') => {
  const source = code === 'en' ? undefined : readFileSync(`locales/${code}.ftl`, 'utf8');
  const language = createLanguage(code, source);
  const { month } = createFormats(language, '', 'medium');
  const { text } = language;
  return wordsOf(name, value, { text, dates: { ...dates, month }, names }).replaceAll(/[\u2068\u2069]/g, '');
};

describe('the words for a filter without a menu', () => {
  it('are never the name of the parameter', () => {
    const forms = [
      'page',
      'page_size',
      'ordering',
      'full_perms',
      'fields',
      'truncate_content',
      'user_access',
    ];
    const others = [...forms, 'include_selection_data', 'more_like_id'];
    for (const name of Object.keys(documentParameters)) {
      if (!others.includes(name)) expect(words(name, '1'), name).not.toMatch(/_| = /);
    }
  });

  it.each([
    ['id__in', '33,34', 'ID: 33, 34'],
    ['created__month', '1', 'Date in January of any year'],
    ['created__month', '13', 'Date in 13 of any year'],
    ['created__day', '24', 'Date on day 24 of any month'],
    ['created__year', '2026', 'Date in 2026'],
    ['created__date__gte', '2026-01-02', 'Date from the day 2026-01-02'],
    ['created__lt', '2026-01-02', 'Date before the day 2026-01-02'],
    ['added__gt', '2026-01-02T10:00:00Z', 'Added after the time 2026-01-02T10:00:00Z'],
    ['added__gt', 'soon', 'Added after soon'],
    ['owner__id__in', '2, 7', 'Owner: Berta, ID 7'],
    ['shared_by__id', '2', 'Shared by: Berta'],
    ['tags__id__all', '3,9', 'Tags: all of Tax, ID 9'],
    ['tags__name__istartswith', 'ta', 'Tags: starts with “ta”'],
    ['correspondent__id__none', '3', 'Correspondent: not ID 3'],
    ['correspondent__isnull', 'false', 'With a correspondent'],
    ['custom_fields__id__in', '4', 'Custom fields: ID 4'],
    ['original_filename__iexact', 'a,b.pdf', 'File name: exactly “a,b.pdf”'],
    ['archive_serial_number__gte', '100', 'Serial number from 100'],
    ['title_content', 'water,gas', 'Title and content: water,gas'],
  ])('say what %s=%s means', (name, value, expected) => {
    expect(words(name, value)).toBe(expected);
  });

  it('follow the language', () => {
    expect(words('created__month', '3', 'de')).toBe('Datum im März eines beliebigen Jahres');
  });

  it('have the name of something new as the last resort', () => {
    expect(words('constructor', '1')).toBe('constructor = 1');
    expect(words('title__isodd', '1')).toBe('title__isodd = 1');
  });
});

import { describe, expect, it } from 'vitest';
import type { DateForm } from './languages.ts';
import { readTyped, writeDate } from './typed-date.ts';

const year = 2026;
const read = (typed: string, form: DateForm = 'dmy.') => readTyped(typed, form, year);
const date = (value: string) => ({ date: value });

describe('a typed date', () => {
  it.each([
    ['9.3.24', '2024-03-09'],
    ['0903', '2026-03-09'],
    ['090324', '2024-03-09'],
    ['09032024', '2024-03-09'],
    ['2024-03-09', '2024-03-09'],
    ['9. 3. 2024', '2024-03-09'],
    ['9.3.2024.', '2024-03-09'],
    [' 9/3/2024 ', '2024-03-09'],
    ['9,3,24', '2024-03-09'],
    ['9-3-24', '2024-03-09'],
    ['2024/3/9', '2024-03-09'],
    ['20240309', '2024-03-09'],
    ['٩.٣.٢٠٢٤', '2024-03-09'],
    ['۲۰۲۴-۰۳-۰۹', '2024-03-09'],
    ['29.02.2024', '2024-02-29'],
    ['12.05.0962', '0962-05-12'],
  ])('%s is %s in the German form', (typed, expected) => {
    expect(read(typed)).toEqual(date(expected));
  });

  it.each<[DateForm, string, string]>([
    ['mdy/', '03/09/2024', '2024-03-09'],
    ['mdy/', '0309', '2026-03-09'],
    ['mdy/', '3.9.24', '2024-03-09'],
    ['mdy/', '2024-03-09', '2024-03-09'],
    ['dmy/', '9/3/24', '2024-03-09'],
    ['ymd-', '240309', '2024-03-09'],
    ['ymd-', '0309', '2026-03-09'],
    ['ymd/', '24/3/9', '2024-03-09'],
    ['ymd.', '2024. 03. 09.', '2024-03-09'],
  ])('with the form %s, %s is %s', (form, typed, expected) => {
    expect(read(typed, form)).toEqual(date(expected));
  });

  it('with a short year means the nearest one', () => {
    expect(read('1.1.75')).toEqual(date('2075-01-01'));
    expect(read('1.1.76')).toEqual(date('1976-01-01'));
    expect(read('1.1.26')).toEqual(date('2026-01-01'));
    expect(read('1.1.00')).toEqual(date('2000-01-01'));
  });

  it('that does not exist names the day', () => {
    expect(read('31.02.2024')).toEqual({ noDay: 31 });
    expect(read('29.02.2023')).toEqual({ noDay: 29 });
    expect(read('31022024')).toEqual({ noDay: 31 });
  });

  it('that is not complete is no date', () => {
    for (const typed of [
      '',
      '9',
      '9.3',
      '9.3.',
      '9.3.2',
      '9.3.202',
      '090',
      '09032',
      '0903202',
      'March 9',
      '9.13.2024',
      '1.2.3.4',
      '9 3 24',
      '0.3.2024',
      '1.1.0004',
    ])
      expect(read(typed), typed).toEqual({});
  });

  it('is written in the form of the language, and reads as the same date', () => {
    const written = (['mdy/', 'dmy/', 'dmy.', 'dmy-', 'ymd-', 'ymd/', 'ymd.'] as const).map((form) => {
      const shown = writeDate('2024-03-09', form);
      expect(read(shown, form)).toEqual(date('2024-03-09'));
      return shown;
    });
    expect(written).toEqual(
      '03/09/2024 09/03/2024 09.03.2024 09-03-2024 2024-03-09 2024/03/09 2024.03.09'.split(' '),
    );
  });
});

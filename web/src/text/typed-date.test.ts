import { describe, expect, it } from 'vitest';
import type { DateForm } from './languages.ts';
import { allYears, readTyped, writeDate } from './typed-date.ts';

const year = 2026;
const read = (typed: string, form: DateForm = 'dmy.') => readTyped(typed, form, year);
const date = (value: string) => ({ date: value });

describe('a typed date', () => {
  it.each<[DateForm, string]>([
    ['mdy/', '0304'],
    ['mdy/', '3/4/26'],
    ['mdy/', '2026-03-04'],
    ['dmy.', '0403'],
    ['dmy.', '4.3.26'],
    ['dmy.', '04032026'],
    ['dmy.', '040326'],
  ])('with the form %s, %s is the fourth of March 2026', (form, typed) => {
    expect(read(typed, form)).toEqual(date('2026-03-04'));
  });

  it('can have the last year that exists, where this makes sense', () => {
    expect(read('31.12.9999')).toEqual({ isStrangeYear: true });
    expect(readTyped('31.12.9999', 'dmy.', year, allYears)).toEqual(date('9999-12-31'));
    expect(readTyped('31121445', 'dmy.', year, allYears)).toEqual({ isStrangeYear: true });
    expect(readTyped('31.02.2026', 'dmy.', year, allYears)).toEqual({ noDay: 31 });
  });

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
    ['12.05.1500', '1500-05-12'],
    ['12.05.2999', '2999-05-12'],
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

  it.each<[DateForm, string, string]>([
    ['dmy.', '20090315', '2009-03-15'],
    ['dmy.', '20121103', '2012-11-03'],
    ['dmy/', '20101112', '2010-11-12'],
    ['dmy-', '20011231', '2001-12-31'],
    ['dmy.', '19120101', '1912-01-01'],
    ['dmy.', '20122012', '2012-12-20'],
    ['dmy.', '19112011', '2011-11-19'],
    ['mdy/', '20090315', '2009-03-15'],
    ['mdy/', '12112009', '2009-12-11'],
  ])('of eight digits with the form %s: %s is %s', (form, typed, expected) => {
    expect(read(typed, form)).toEqual(date(expected));
  });

  it('of eight digits that begin with the year means this year in every language', () => {
    for (const form of ['mdy/', 'dmy/', 'dmy.', 'dmy-', 'ymd-', 'ymd/', 'ymd.'] as const)
      for (let time = Date.UTC(1990, 0, 1); time < Date.UTC(2040, 0, 1); time += 24 * 60 * 60 * 1000) {
        const day = new Date(time).toISOString().slice(0, 10);
        if (read(day.replaceAll('-', ''), form).date !== day) expect.fail(`${form}, ${day}`);
      }
  });

  it('has a year from 1500 to 2999', () => {
    const strange = { isStrangeYear: true };
    for (const typed of ['12.05.0962', '12.05.1499', '12.05.3000', '1.1.0004', '1445-09-10', '12050962'])
      expect(read(typed), typed).toEqual(strange);
    // Today in Persia, in the calendar that is used there.
    expect(read('1402-12-19', 'ymd-')).toEqual(strange);
    expect(read('۱۴۰۲/۱۲/۱۹', 'ymd-')).toEqual(strange);
  });

  it('with a short year needs the sign of the form where the year comes first', () => {
    for (const typed of ['09.03.24', '09/03/24', '9,3,24']) expect(read(typed, 'ymd-'), typed).toEqual({});
    expect(read('09-03-24', 'ymd-')).toEqual(date('2009-03-24'));
    expect(read('09-03-24', 'ymd/')).toEqual({});
    expect(read('2009/03/24', 'ymd-')).toEqual(date('2009-03-24'));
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

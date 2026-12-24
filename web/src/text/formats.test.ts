import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createLanguage } from './catalog.ts';
import { createFormats } from './formats.ts';

const formats = (code: string, dateLanguage = '', length: 'short' | 'medium' | 'long' = 'medium') =>
  createFormats(createLanguage(code), dateLanguage, length);
/** Browsers put several kinds of spaces between a number and its unit. */
const plain = (text: string) => text.replace(/[\u2066-\u2069]/g, '').replace(/\s/g, ' ');

describe('a date', () => {
  it('has three lengths, and its months follow the date language', () => {
    expect(formats('en-us', '', 'short').day('2024-03-09')).toBe('3/9/24');
    expect(formats('en-us').day('2024-03-09')).toBe('Mar 9, 2024');
    expect(formats('en-us', '', 'long').day('2024-03-09')).toBe('March 9, 2024');
    expect(formats('en-us', 'de-de', 'long').day('2024-03-09')).toBe('9. März 2024');
    expect(formats('vi-vn', '', 'long').day('2024-03-09')).toBe('9 tháng 3, 2024');
  });

  it('is always year, month, day with iso-8601', () => {
    for (const length of ['short', 'medium', 'long'] as const) {
      const iso = formats('de-de', 'iso-8601', length);
      expect(iso.day('2024-03-09')).toBe('2024-03-09');
      expect(iso.time('2024-03-09T14:05:00')).toBe('2024-03-09 14:05');
      expect(iso.dateForm).toBe('ymd-');
    }
  });

  it('follows the language of the texts when the stored one is unknown', () => {
    expect(formats('de-de', 'xx-yy').day('2024-03-09')).toBe('09.03.2024');
    expect(formats('de-de', 'xx-yy').dateForm).toBe('dmy.');
  });

  it('has the same year in every language', () => {
    expect(formats('en-us', 'fa-ir').day('2024-03-09')).toContain('۲۰۲۴');
  });
});

describe('a recent time', () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: new Date('2026-06-15T12:00:00Z') });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it.each([
    ['2026-06-15T11:59:30Z', 'just now'],
    ['2026-06-15T12:00:30Z', 'just now'],
    ['2026-06-15T11:59:00Z', '1 minute ago'],
    ['2026-06-15T09:30:00Z', '2 hours ago'],
    ['2026-06-14T11:00:00Z', 'yesterday'],
    ['2026-06-12T11:00:00Z', '3 days ago'],
    ['2026-06-08T11:00:00Z', undefined],
    ['2026-06-15T12:05:00Z', undefined],
  ])('%s is "%s"', (time, words) => {
    expect(formats('en-us').ago(time, Date.now())).toBe(words);
  });

  it('has the language of the texts, and not the one of the dates', () => {
    expect(formats('en-us', 'de-de').ago('2026-06-12T11:00:00Z', Date.now())).toBe('3 days ago');
    expect(formats('vi-vn').ago('2026-06-12T11:00:00Z', Date.now())).toBe('3 days ago');
  });
});

describe('a number', () => {
  it('has the signs of the language', () => {
    expect(formats('en-us').number(12345.6)).toBe('12,345.6');
    expect(formats('de-de').number(12345.6)).toBe('12.345,6');
    expect(plain(formats('fr-fr').number(0.25, { style: 'percent' }))).toBe('25 %');
  });

  it.each([
    [0, '0 B'],
    [1023, '1,023 B'],
    [1024, '1 KB'],
    [1536, '2 KB'],
    [1024 ** 2 - 1, '1.0 MB'],
    [1024 ** 2 * 1.25, '1.3 MB'],
    [1024 ** 3 * 2, '2.0 GB'],
    [1024 ** 4 * 1.234, '1.23 TB'],
    [1024 ** 5 * 5000, '5,000.00 PB'],
  ])('of %d bytes is %s', (bytes, size) => {
    expect(plain(formats('en-us').fileSize(bytes))).toBe(size);
  });

  it('of bytes has the decimal sign of the language', () => {
    expect(plain(formats('de-de').fileSize(1024 ** 2 * 1.5))).toBe('1,5 MB');
  });
});

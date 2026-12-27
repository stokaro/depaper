import { describe, expect, test } from 'vitest';
import { joined, type Lines, messagesIn, readAgain, withNews } from './lines.ts';

const line = (number: number) => `[2026-12-27 10:00:00,${number}] [INFO] [paperless.tasks] line ${number}`;
const from = (first: number, count: number) =>
  Array.from({ length: count }, (_, index) => line(first + index));
const lines = (first: number, count: number): Lines => ({ first, lines: from(first, count) });

describe('messagesIn', () => {
  test('a line without a level belongs to the message before it', () => {
    const file = [
      '    the end of a message',
      '[2026-12-27 10:00:00,001] [DEBUG] [paperless.consumer] one',
      '[2026-12-27 10:00:00,002] [ERROR] [paperless.consumer] [1f0c2d3e] two',
      '    [2026-12-27 10:00:00,003] [INFO] [paperless.auth] no message of its own',
      '',
      '[2026-12-27 10:00:00,004] [CRITICAL] [paperless.db] three',
      '[a] [LOUD] [b] four',
    ];
    expect(messagesIn({ first: 7, lines: file })).toEqual([
      { id: 7, level: undefined, text: file[0] },
      { id: 8, level: 'debug', text: file[1] },
      { id: 9, level: 'error', text: `${file[2]}\n${file[3]}\n` },
      { id: 12, level: 'critical', text: `${file[5]}\n${file[6]}` },
    ]);
  });
});

test('a place without lines is no part of a message', () => {
  const gap = { first: 3, lines: [line(3), null, null, '    the end of a message', line(7)] };
  expect(messagesIn(gap).map(({ id, text }) => [id, text])).toEqual([
    [3, line(3)],
    [4, null],
    [6, '    the end of a message'],
    [7, line(7)],
  ]);
});

describe('joined', () => {
  test('new lines come behind the others, and the oldest ones go', () => {
    expect(joined(lines(0, 100), from(20, 90), 100)).toEqual(lines(10, 100));
  });

  test('nothing new is the same object, so nothing draws again', () => {
    const before = lines(0, 100);
    expect(joined(before, from(20, 80), 100)).toBe(before);
    expect(joined(lines(0, 3), from(0, 3), 100)).toEqual(lines(0, 3));
  });

  test('the end of the file can have more lines than the page', () => {
    expect(joined(lines(100, 100), from(20, 200), 100)).toEqual(lines(120, 100));
    const before = lines(100, 100);
    expect(joined(before, from(0, 200), 100)).toBe(before);
  });

  test('a short file grows', () => {
    expect(joined(lines(0, 3), from(0, 5), 100)).toEqual(lines(0, 5));
  });

  test('lines that do not touch are no end of these', () => {
    expect(joined(lines(0, 100), from(200, 60), 100)).toBeUndefined();
    expect(joined(lines(0, 0), from(0, 60), 100)).toBeUndefined();
    const empty = lines(0, 0);
    expect(joined(empty, [], 100)).toBe(empty);
    // A new file has only a few lines.
    expect(joined(lines(0, 100), from(100, 3), 100)).toBeUndefined();
  });

  test('a few equal lines are no proof', () => {
    const before = { first: 0, lines: [...from(0, 99), ''] };
    expect(joined(before, ['', ...from(300, 80)], 1000)).toBeUndefined();
  });
});

test('lines that were read again have new numbers', () => {
  expect(readAgain(undefined, from(5, 2)).first).toBe(0);
  expect(readAgain(lines(10, 100), from(5, 2)).first).toBe(111);
});

describe('withNews', () => {
  test('the first lines stay, also when the file has more than the limit', () => {
    expect(withNews(lines(0, 100), lines(40, 100))).toEqual(lines(0, 140));
  });

  test('without news, it is the same object', () => {
    const shown = lines(0, 100);
    expect(withNews(shown, lines(20, 80))).toBe(shown);
  });

  test('a gap has a mark, also after the lines were read again', () => {
    const shown = lines(0, 100);
    expect(withNews(shown, lines(100, 1))).toEqual(lines(0, 101));
    expect(withNews(shown, lines(102, 2)).lines.slice(99)).toEqual([
      line(99),
      null,
      null,
      line(102),
      line(103),
    ]);
    const again = readAgain(shown, from(300, 2));
    expect(withNews(shown, again).lines.slice(99)).toEqual([line(99), null, line(300), line(301)]);
  });
});

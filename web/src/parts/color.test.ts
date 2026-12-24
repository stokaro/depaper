import { describe, expect, it } from 'vitest';
import { longColor, randomColor, readColor } from './color.ts';

describe('a typed color', () => {
  it.each([
    ['#7722aa', '#7722aa'],
    [' 7722AA ', '#7722aa'],
    ['', ''],
    ['  ', ''],
  ])('%j is %j', (typed, color) => {
    expect(readColor(typed)).toBe(color);
  });

  it.each(['#72a', '#7722a', '#7722aaff', 'purple', '#7722ag', '##7722aa', '# 7722aa'])(
    '%j is none yet',
    (typed) => {
      expect(readColor(typed)).toEqual({ typed });
    },
  );

  it('has its short form only at the end, because it is on the way to each long one', () => {
    expect([longColor('#72a'), longColor('72A')]).toEqual(['#7722aa', '#7722aa']);
    for (const other of ['#7722aa', '#72', 'red ', '']) expect(longColor(other)).toBeUndefined();
  });
});

it('a random color is a color, and not always the same', () => {
  const colors = Array.from({ length: 200 }, () => randomColor());
  for (const color of colors) expect(color).toMatch(/^#[0-9a-f]{6}$/);
  expect(new Set(colors).size).toBeGreaterThan(100);
  // Both ends of each range.
  expect(randomColor(() => 0)).toMatch(/^#[0-9a-f]{6}$/);
  expect(randomColor(() => 0.999_999)).toMatch(/^#[0-9a-f]{6}$/);
});

import { expect, it } from 'vitest';
import { contrast, ownColor } from './theme.ts';

const pair = (value: string | undefined) =>
  value?.match(/^light-dark\((#[0-9a-f]{6}), (#[0-9a-f]{6})\)$/)?.slice(1) ?? [];

it('an own color is readable in both themes', () => {
  // The middle of the backgrounds, both ends, and strong colors.
  for (const color of ['#7722aa', '#000033', '#ffff66', '#808080', '#ff0000', '#ffffff', '#000000']) {
    const tokens = ownColor(color);
    const [light = '', dark = ''] = pair(tokens['--press']);
    const [onLight = '', onDark = ''] = pair(tokens['--on-press']);
    for (const background of ['#dfe5e9', '#fdfdfc', '#eef1f3'])
      expect(contrast(light, background), color).toBeGreaterThanOrEqual(4.5);
    for (const background of ['#12181c', '#1b2328', '#232d33'])
      expect(contrast(dark, background), color).toBeGreaterThanOrEqual(4.5);
    expect(contrast(light, onLight), color).toBeGreaterThanOrEqual(4.5);
    expect(contrast(dark, onDark), color).toBeGreaterThanOrEqual(4.5);
  }
});

it('a readable color stays as it is', () => {
  expect(pair(ownColor('#7722aa')['--press'])[0]).toBe('#7722aa');
  expect(ownColor('')).toEqual({});
});

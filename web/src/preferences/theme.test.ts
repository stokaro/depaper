import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import { contrast, ownColor, productColor, tagColors } from './theme.ts';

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

it('the color of the product is the one of the style sheet', () => {
  const tokens = readFileSync(new URL('../styles/tokens.css', import.meta.url), 'utf8');
  expect(tokens).toContain(`--press: light-dark(${productColor}, `);
  // The first page has these two before any style. The light one must come first, see `applyTheme`.
  const page = readFileSync(new URL('../../index.html', import.meta.url), 'utf8');
  const bars = [...page.matchAll(/media="\(prefers-color-scheme: (\w+)\)" content="(#\w+)"/g)];
  expect(bars.map(([, mode]) => mode)).toEqual(['light', 'dark']);
  expect(tokens).toContain(`--steel: light-dark(${bars.map(([, , color]) => color).join(', ')});`);
});

it('the text on a tag is readable on every color', () => {
  for (let step = 0; step < 4096; step += 1) {
    const color = `#${[8, 4, 0].map((shift) => ((step >> shift) & 15).toString(16).repeat(2)).join('')}`;
    expect(contrast(tagColors(color).color ?? '', color), color).toBeGreaterThanOrEqual(4.5);
  }
  expect(tagColors('blue')).toEqual({});
});

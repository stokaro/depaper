/** The look that a user has chosen: light or dark, and an own color for what can be pressed. */

import { type Json, readPreference } from './table.ts';

type Color = [number, number, number];

/** What the color of the product in tokens.css is on a light page. */
export const productColor = '#0b5468';

/**
 * The backgrounds of tokens.css that are the closest to the text on them. A
 * color that is readable there is readable everywhere.
 */
const backgrounds = { light: '#dfe5e9', dark: '#232d33' };

/** WCAG asks for this contrast between a text and its background. */
const readable = 4.5;

const parse = (hex: string): Color =>
  [1, 3, 5].map((start) => Number.parseInt(hex.slice(start, start + 2), 16)) as Color;

const format = (color: Color) =>
  `#${color.map((part) => Math.round(part).toString(16).padStart(2, '0')).join('')}`;

function luminance(color: Color): number {
  const [red, green, blue] = color.map((part) => {
    const value = part / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  }) as Color;
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

export function contrast(one: string, other: string): number {
  const [dark, light] = [luminance(parse(one)), luminance(parse(other))].sort((a, b) => a - b) as [
    number,
    number,
  ];
  return (light + 0.05) / (dark + 0.05);
}

const mix = (color: Color, other: Color, part: number) =>
  color.map((value, index) => value + ((other[index] ?? 0) - value) * part) as Color;

/**
 * The colors of a tag. The API has a text color too, but its rule is the one that
 * other clients expect, and the text can be hard to read. Black or white always
 * reaches the contrast. A color that is none gives a tag without a color.
 */
export function tagColors(color: string): { backgroundColor?: string; color?: string } {
  if (!/^#[0-9a-f]{6}$/i.test(color)) return {};
  const isDark = contrast(color, '#ffffff') > contrast(color, '#000000');
  return { backgroundColor: color, color: isDark ? '#ffffff' : '#000000' };
}

interface Shades {
  press: string;
  strong: string;
  on: string;
}

/** Makes a color as much darker or lighter as its background needs. */
function shades(color: string, theme: 'light' | 'dark'): Shades {
  const away: Color = theme === 'light' ? [0, 0, 0] : [255, 255, 255];
  let part = 0;
  while (part < 1 && contrast(format(mix(parse(color), away, part)), backgrounds[theme]) < readable) {
    part += 0.05;
  }
  const press = mix(parse(color), away, Math.min(part, 1));
  const black = '#101010';
  const white = '#ffffff';
  return {
    press: format(press),
    strong: format(mix(press, away, 0.25)),
    on: contrast(format(press), black) > contrast(format(press), white) ? black : white,
  };
}

/** The values of the tokens for an own color, or nothing for the color of the product. */
export function ownColor(color: string): Record<string, string> {
  if (!color) return {};
  const [light, dark] = [shades(color, 'light'), shades(color, 'dark')];
  return {
    '--press': `light-dark(${light.press}, ${dark.press})`,
    '--press-strong': `light-dark(${light.strong}, ${dark.strong})`,
    '--on-press': `light-dark(${light.on}, ${dark.on})`,
  };
}

const tokens = ['--press', '--press-strong', '--on-press'];

export function applyTheme(stored: Json, { style, dataset }: HTMLElement = document.documentElement): void {
  const followsSystem = readPreference(stored, 'dark_mode.use_system');
  const theme = readPreference(stored, 'dark_mode.enabled') ? 'dark' : 'light';
  // tokens.css has the rest. The server writes the same into index.html.
  dataset.theme = followsSystem ? 'system' : theme;
  // The page has a light and a dark color for the bar that a phone draws above it, in this order.
  document.querySelectorAll<HTMLMetaElement>('meta[name=theme-color]').forEach((bar, place) => {
    const mode = place === 0 ? 'light' : 'dark';
    const chosen = mode === theme ? 'all' : 'not all';
    bar.media = followsSystem ? `(prefers-color-scheme: ${mode})` : chosen;
  });
  const own = ownColor(readPreference(stored, 'theme.color'));
  for (const token of tokens) {
    if (own[token]) style.setProperty(token, own[token]);
    else style.removeProperty(token);
  }
}

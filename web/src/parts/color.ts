import type { Unclear } from './unclear.ts';

/**
 * Reads what a user has typed or pasted, with or without the sign in front. A color has six digits, as the API
 * has it, for example #7722aa. An empty text means no color.
 */
export function readColor(typed: string): string | Unclear {
  const text = typed.trim();
  if (!text) return '';
  const digits = /^#?([0-9a-f]{6})$/i.exec(text)?.[1];
  return digits ? `#${digits.toLowerCase()}` : { typed };
}

/**
 * The color for its short form, such as #72a. Everybody who types a whole color passes a short one on the way,
 * so this counts only when the user is done.
 */
export function longColor(typed: string): string | undefined {
  const digits = /^#?([0-9a-f]{3})$/i.exec(typed.trim())?.[1];
  return digits && `#${[...digits.toLowerCase()].map((digit) => digit + digit).join('')}`;
}

/** A clear color of any kind, neither gray nor almost black or white. */
export function randomColor(random: () => number = Math.random): string {
  const hue = random() * 360;
  const strength = 0.5 + random() * 0.3;
  const light = 0.3 + random() * 0.25;
  const reach = strength * Math.min(light, 1 - light);
  const part = (start: number) => {
    const place = (start + hue / 30) % 12;
    const value = light - reach * Math.max(-1, Math.min(place - 3, 9 - place, 1));
    return Math.round(value * 255)
      .toString(16)
      .padStart(2, '0');
  };
  return `#${part(0)}${part(8)}${part(4)}`;
}

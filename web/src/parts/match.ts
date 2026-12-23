import type { Name } from '../api/client.ts';

const plain = (text: string): string => text.trim().normalize().toLowerCase();

/**
 * The entries that have exactly this name. Upper and lower case do not count, unless one of several entries
 * has the text in exactly this way.
 */
export function named<Item extends Name>(items: Item[], text: string): Item[] {
  const wanted = plain(text);
  const found = items.filter(({ name }) => plain(name) === wanted);
  const exact = found.filter(({ name }) => name === text.trim());
  return exact.length ? exact : found;
}

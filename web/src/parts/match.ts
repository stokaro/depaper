interface Named {
  name: string;
}

const plain = (text: string): string => text.trim().normalize().toLowerCase();

/**
 * The entries that have exactly this name. Upper and lower case do not count, unless one of several entries
 * has the text in exactly this way.
 */
export function named<Item extends Named>(items: Item[], text: string): Item[] {
  const wanted = plain(text);
  const found = items.filter(({ name }) => plain(name) === wanted);
  const exact = found.filter(({ name }) => name === text.trim());
  return exact.length ? exact : found;
}

/** Without accents and in small letters, so that "muller" finds "Müller". */
export const simple = (text: string): string =>
  text.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().replaceAll('ß', 'ss');

/** Whether a text has all typed words, in any order. */
export function hasWords(text: string, typed: string): boolean {
  const found = simple(text);
  return simple(typed)
    .split(/\s+/)
    .every((word) => found.includes(word));
}

/** The entries of a filter menu: their order and the search in them. */

export interface Entry {
  id: number;
  name: string;
  color?: string;
  /** The names of the tags above this one, the highest first. */
  above: string[];
  /** Documents with it in the present list. */
  count: number;
}

interface Source {
  id: number;
  name: string;
  color?: string;
  parent?: number | null;
}

/** Without accents and in small letters, so that "muller" finds "Müller". */
export const plain = (text: string): string =>
  text.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().replaceAll('ß', 'ss');

/**
 * Sorts the entries: the chosen ones first, then those with documents, then
 * the others, and each part by name. A tag stands below its parent. The parent
 * moves up when one of its children does.
 */
export function sortEntries(
  sources: Iterable<Source>,
  counts: ReadonlyMap<number, number>,
  chosen: ReadonlySet<number>,
  languages: string[],
): Entry[] {
  const { compare } = new Intl.Collator(languages, { numeric: true });
  const all = new Map([...sources].map((source) => [source.id, source]));
  const children = new Map<number | null, Source[]>();
  for (const source of all.values()) {
    // The parent can be private.
    const parent = source.parent != null && all.has(source.parent) ? source.parent : null;
    const siblings = children.get(parent);
    if (siblings) siblings.push(source);
    else children.set(parent, [source]);
  }
  const ranks = new Map<number, number>();
  const rank = (source: Source): number => {
    const known = ranks.get(source.id);
    if (known !== undefined) return known;
    ranks.set(source.id, 2);
    const own = chosen.has(source.id) ? 0 : counts.get(source.id) ? 1 : 2;
    const best = Math.min(own, ...(children.get(source.id) ?? []).map(rank));
    ranks.set(source.id, best);
    return best;
  };
  const entries: Entry[] = [];
  const add = (parent: number | null, above: string[]) => {
    const siblings = [...(children.get(parent) ?? [])];
    siblings.sort((one, other) => rank(one) - rank(other) || compare(one.name, other.name));
    for (const { id, name, color } of siblings) {
      entries.push({ id, name, above, count: counts.get(id) ?? 0, ...(color && { color }) });
      add(id, [...above, name]);
    }
  };
  add(null, []);
  return entries;
}

/** The entries whose names have all typed words, in any order. */
export function findEntries(entries: Entry[], typed: string): Entry[] {
  const words = plain(typed).split(/\s+/).filter(Boolean);
  if (!words.length) return entries;
  return entries.filter(({ name }) => {
    const text = plain(name);
    return words.every((word) => text.includes(word));
  });
}

/** The entry that Enter picks: the only one, or the one with exactly this name. */
export function onlyEntry(found: Entry[], typed: string): Entry | undefined {
  if (!typed.trim()) return undefined;
  if (found.length === 1) return found[0];
  const exact = found.filter(({ name }) => plain(name) === plain(typed.trim()));
  return exact.length === 1 ? exact[0] : undefined;
}

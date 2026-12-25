import type { Label } from './kinds.ts';

/** One line of the list. */
export interface LabelRow {
  id: number;
  label: Label;
  /** 1 for an entry at the top. */
  level: number;
  /** The name of the tag above this one in the list. */
  above: string | undefined;
  /** The IDs of everything below this tag, on every level. The user sees them all. */
  below: number[];
}

/** The tree as the lines of a list: each tag comes before the ones below it. */
export const rowsOf = (labels: readonly Label[], level = 1, above?: string): LabelRow[] =>
  labels.flatMap((label) => {
    const lower = rowsOf(label.children ?? [], level + 1, label.name);
    return [{ id: label.id, label, level, above, below: lower.map(({ id }) => id) }, ...lower];
  });

/** What goes away with these entries, although nobody has chosen it. */
export function alsoGone(chosen: readonly LabelRow[]): number[] {
  const ids = new Set(chosen.map(({ id }) => id));
  return [...new Set(chosen.flatMap(({ below }) => below))].filter((id) => !ids.has(id));
}

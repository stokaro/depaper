/** The rules for tags below each other. The server has the same ones, and it is right if they differ. */

export interface InTree {
  id: number;
  parent: number | null;
}

export type Known<Tag extends InTree> = ReadonlyMap<number, Tag>;

/** A tag with everything above it, the highest first. Damaged data could have a circle. */
export function tagPath<Tag extends InTree>(tag: Tag, tags: Known<Tag>): Tag[] {
  const path = [tag];
  for (let above = tag.parent; above !== null; above = path[0]?.parent ?? null) {
    const next = tags.get(above);
    if (!next || path.includes(next)) break;
    path.unshift(next);
  }
  return path;
}

/** All tags below this one, on every level. */
export function tagsBelow(id: number, tags: Known<InTree>): number[] {
  const children = new Map<number, number[]>();
  for (const { id: child, parent } of tags.values()) {
    if (parent !== null) children.set(parent, [...(children.get(parent) ?? []), child]);
  }
  const below: number[] = [];
  const open = [id];
  for (let next = open.pop(); next !== undefined; next = open.pop()) {
    for (const child of children.get(next) ?? []) {
      if (child === id || below.includes(child)) continue;
      below.push(child);
      open.push(child);
    }
  }
  return below;
}

const above = (id: number, tags: Known<InTree>): number[] => {
  const tag = tags.get(id);
  return tag ? tagPath(tag, tags).map((one) => one.id) : [id];
};

/** Whether a tag lies below another one, on any level. The other one can be without a name here. */
export function isBelow(id: number, other: number, tags: Known<InTree>): boolean {
  const passed = new Set<number>();
  for (let next = tags.get(id)?.parent; next != null && !passed.has(next); next = tags.get(next)?.parent) {
    if (next === other) return true;
    passed.add(next);
  }
  return false;
}

/** Chooses a tag, and the ones above it. */
export const withTag = (chosen: number[], id: number, tags: Known<InTree>): number[] => [
  ...new Set([...chosen, ...above(id, tags)]),
];

/** Takes a tag away with everything below it, and the ones above it that no other chosen tag needs. */
export function withoutTag(chosen: number[], id: number, tags: Known<InTree>): number[] {
  const gone = new Set([id, ...tagsBelow(id, tags)]);
  let left = chosen.filter((one) => !gone.has(one));
  // From the nearest one to the highest: a parent that stays keeps all above it.
  for (const parent of above(id, tags).slice(0, -1).reverse()) {
    const below = new Set(tagsBelow(parent, tags));
    if (left.some((one) => below.has(one))) break;
    left = left.filter((one) => one !== parent);
  }
  return left;
}

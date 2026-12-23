/** A part of a list: the documents from the place `start` on, counted from 0. */
export interface Part {
  ids: readonly number[];
  start: number;
  count: number;
}

/** So many documents can arrive or leave between two looks at the list, and the open one is still found. */
const reach = 100;

/**
 * The page of another size that has everything around a page of the list. One answer has the whole part.
 * Two pages from different moments do not fit together: when the documents of the first page have left the
 * list, the second page begins further on, and "next" would leave out what stands between them.
 */
export function pageAround(page: number, pageSize: number): { page: number; pageSize: number } {
  const more = Math.max(reach, pageSize);
  const first = Math.max(0, (page - 1) * pageSize - more);
  const end = page * pageSize + more;
  for (let size = end - first; ; size += 1) {
    const before = Math.floor(first / size);
    if (end <= (before + 1) * size) return { page: before + 1, pageSize: size };
  }
}

/**
 * The order in which the user goes from one document to the next. It follows the list while the open document
 * stays between its neighbors. A save can move the document, for example with another date. The user then goes
 * on at the old place and leaves nothing out.
 */
export function follow(order: readonly number[], id: number, part: Part | undefined): readonly number[] {
  const place = part?.ids.indexOf(id) ?? -1;
  if (!part || place < 0) return order;
  const at = order.indexOf(id);
  if (at < 0) return part.ids;
  const isHere = (other: number) => part.ids.includes(other);
  const before = order.slice(0, at).findLast(isHere);
  const after = order.slice(at + 1).find(isHere);
  const isMoved =
    (before !== undefined && part.ids.indexOf(before) > place) ||
    (after !== undefined && part.ids.indexOf(after) < place);
  return isMoved ? order : part.ids;
}

/** The document from which the user has come to this one, and on which side of it this one stood. */
export interface Origin {
  id: number;
  isBefore: boolean;
}

/**
 * The order with the open document in it. It can have left the list right before it was opened. Then it gets
 * its place back, next to the one that the user came from, and the user can go on from there.
 */
export function withOpen(
  order: readonly number[],
  id: number,
  origin: Origin | undefined,
): readonly number[] {
  if (!origin || order.includes(id)) return order;
  const at = order.indexOf(origin.id);
  return at < 0 ? order : order.toSpliced(origin.isBefore ? at + 1 : at, 0, id);
}

/** The documents before and behind this one, without those that have left the list since then. */
export function beside(
  order: readonly number[],
  id: number,
  part: Part | undefined,
): { previous?: number | undefined; next?: number | undefined } {
  const at = order.indexOf(id);
  if (at < 0) return {};
  const [before, after] = [order.slice(0, at), order.slice(at + 1)];
  const old = { previous: before.at(-1), next: after[0] };
  if (!part) return old;
  const ids = part.ids.filter((other) => other !== id);
  const previous = before.findLast((other) => ids.includes(other));
  const next = after.find((other) => ids.includes(other));
  if (previous === undefined && next === undefined) {
    // Everything has moved out of sight, so the old order is the best guess. An answer with the whole list
    // is no guess.
    return part.start === 0 && part.ids.length >= part.count ? {} : old;
  }
  return {
    previous:
      previous ?? ids.slice(0, ids.indexOf(next as number)).findLast((other) => !after.includes(other)),
    next: next ?? ids.slice(ids.indexOf(previous as number) + 1).find((other) => !before.includes(other)),
  };
}

/** Whether the list goes on right behind the end of this part, so that a part around this place is better. */
export function isNearEdge({ ids, start, count }: Part, place: number): boolean {
  const edge = reach / 10;
  return (start > 0 && place < edge) || (start + ids.length < count && place >= ids.length - edge);
}

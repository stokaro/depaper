import type { Tag } from '../api/client.ts';
import { type InTree, isBelow, type Known, withTag } from '../parts/tag-tree.ts';

/** The tags around one request. */
export interface TagRequest {
  /** What the document had before. */
  before: readonly number[];
  /** What the page showed when it sent the request. */
  shown: readonly number[];
  /** What the document has now. */
  after: readonly number[];
}

/** What the server did to some tags that nobody has asked for, with the reason. */
export interface TagChange {
  /** `stayed` is a tag that the user has removed, and `added` one that is new. */
  way: 'stayed' | 'added' | 'removed';
  /** `below` and `above` are the place of the other tags. Without a reason, the page does not know it. */
  reason: 'below' | 'above' | 'hidden' | 'inbox' | undefined;
  tags: number[];
  /** The tags that are the reason. */
  others: number[];
}

/** The tags where the answer differs from what the page showed. */
export const differences = ({ shown, after }: TagRequest): number[] => [
  ...after.filter((id) => !shown.includes(id)),
  ...shown.filter((id) => !after.includes(id)),
];

/** Compares the answer of the server with what the page showed. Changes with the same reason are one entry. */
export function compareTags(
  { before, shown, after }: TagRequest,
  tags: Known<Tag>,
  /** Whether the user lets each save take the inbox tags away. */
  removesInboxTags: boolean,
): TagChange[] {
  const removed = before.filter((id) => !shown.includes(id));
  const inbox = shown.filter((id) => removesInboxTags && !after.includes(id) && tags.get(id)?.is_inbox_tag);
  const changes: TagChange[] = [];
  const add = (change: TagChange) => {
    const same = changes.find(({ way, reason }) => way === change.way && reason === change.reason);
    if (!same) return changes.push(change);
    same.tags.push(...change.tags);
    same.others = [...new Set([...same.others, ...change.others])];
  };
  for (const id of differences({ before, shown, after })) {
    if (after.includes(id)) {
      const way = before.includes(id) ? 'stayed' : 'added';
      // Only what the user wanted is a reason, and not another tag that the server has kept.
      const others = shown.filter((other) => after.includes(other) && isBelow(other, id, tags));
      // A tag that became private itself can stay for this reason alone.
      const isHidden =
        way === 'stayed' && tags.has(id) && !others.length && after.some((other) => !tags.has(other));
      add({ way, reason: others.length ? 'below' : isHidden ? 'hidden' : undefined, tags: [id], others });
      continue;
    }
    const others = removed.filter((other) => isBelow(id, other, tags));
    const isInbox = removesInboxTags && tags.get(id)?.is_inbox_tag;
    if (!others.length && !isInbox) others.push(...inbox.filter((other) => isBelow(id, other, tags)));
    const reason = others.length ? 'above' : isInbox ? 'inbox' : undefined;
    add({ way: 'removed', reason, tags: [id], others });
  }
  return changes;
}

/**
 * The tags that go away with the inbox tags, if each save takes these away. The server keeps the ones that the
 * same save adds, with everything above them.
 */
export function goneWithInbox(
  stored: readonly number[],
  shown: readonly number[],
  tags: Known<Tag>,
): { tags: number[]; parents: number[] } | undefined {
  const added = shown
    .filter((id) => !stored.includes(id))
    .reduce<number[]>((all, id) => withTag(all, id, tags), []);
  const old = shown.filter((id) => !added.includes(id));
  const inbox = old.filter((id) => tags.get(id)?.is_inbox_tag);
  const gone = old.filter((id) => !inbox.includes(id) && inbox.some((parent) => isBelow(id, parent, tags)));
  if (!gone.length) return undefined;
  return { tags: gone, parents: inbox.filter((parent) => gone.some((id) => isBelow(id, parent, tags))) };
}

/** Tags that are still chosen below a tag that the user has removed. The server would remove them too. */
export interface LeftBelow {
  tags: number[];
  /** The removed ones above them. */
  parents: number[];
  /** All removed tags that must come back with them. */
  needed: number[];
  /** Somebody else has added or moved them. Otherwise it is not known. */
  areNew: boolean;
}

/**
 * Finds them in a form. A tag with a name goes away with all below it, so what is left there has come since. Tags that
 * the user may not see go away alone, because the page cannot know what lies below them.
 */
export function leftBelowRemoved(
  stored: readonly number[],
  shown: readonly number[],
  tags: Known<InTree>,
): LeftBelow | undefined {
  const removed = stored.filter((id) => !shown.includes(id));
  const below = (id: number) => removed.filter((parent) => isBelow(id, parent, tags));
  const found = stored.filter((id) => shown.includes(id) && below(id).length > 0);
  if (!found.length) return undefined;
  const parents = removed.filter((parent) => found.some((id) => isBelow(id, parent, tags)));
  const isPrivate = (id: number) => !tags.has(id);
  // What lies above a private tag is unknown. It can be any other private one.
  const areNew = !parents.some(isPrivate);
  const needed = areNew ? parents : removed.filter((id) => parents.includes(id) || isPrivate(id));
  return { tags: found, parents, needed, areNew };
}

/** The user keeps these tags, and with them the ones above. */
export const keepLeft = (shown: number[], { tags: left, needed }: LeftBelow, tags: Known<InTree>): number[] =>
  left.reduce((chosen, id) => withTag(chosen, id, tags), [...new Set([...shown, ...needed])]);

/** These tags go away with the ones that the user has removed. */
export const removeLeft = (shown: number[], { parents }: LeftBelow, tags: Known<InTree>): number[] =>
  shown.filter((id) => !parents.some((parent) => isBelow(id, parent, tags)));

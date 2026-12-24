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
      const isHidden = way === 'stayed' && !others.length && after.some((other) => !tags.has(other));
      add({ way, reason: others.length ? 'below' : isHidden ? 'hidden' : undefined, tags: [id], others });
      continue;
    }
    const others = removed.filter((other) => isBelow(id, other, tags));
    const isInbox = removesInboxTags && tags.get(id)?.is_inbox_tag;
    const reason = others.length ? 'above' : isInbox ? 'inbox' : undefined;
    add({ way: 'removed', reason, tags: [id], others });
  }
  return changes;
}

/** Tags that came to the document below a tag that the user has removed. The server would remove them too. */
export interface NewBelow {
  tags: number[];
  /** The removed ones above them. */
  parents: number[];
}

/** Finds them in a form. The user alone cannot get there, because a tag goes away with all below it. */
export function newBelowRemoved(
  stored: readonly number[],
  shown: readonly number[],
  tags: Known<InTree>,
): NewBelow | undefined {
  const removed = stored.filter((id) => !shown.includes(id));
  const below = (id: number) => removed.filter((parent) => isBelow(id, parent, tags));
  const found = stored.filter((id) => shown.includes(id) && below(id).length > 0);
  if (!found.length) return undefined;
  return { tags: found, parents: removed.filter((parent) => found.some((id) => isBelow(id, parent, tags))) };
}

/** The user keeps the new tags, and with them the ones above. */
export const keepNew = (shown: number[], { tags: found }: NewBelow, tags: Known<InTree>): number[] =>
  found.reduce((chosen, id) => withTag(chosen, id, tags), shown);

/** The new tags go away with the ones that the user has removed. */
export const removeNew = (shown: number[], { parents }: NewBelow, tags: Known<InTree>): number[] =>
  shown.filter((id) => !parents.some((parent) => isBelow(id, parent, tags)));

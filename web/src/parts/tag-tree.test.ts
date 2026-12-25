import { describe, expect, it } from 'vitest';
import {
  type InTree,
  isBelow,
  mostLevels,
  possibleParents,
  tagPath,
  tagsBelow,
  withoutTag,
  withTag,
} from './tag-tree.ts';

/** House > (Rent > 2026, Repairs), and Car alone. */
const tags = new Map<number, InTree>(
  [
    { id: 1, parent: null },
    { id: 2, parent: 1 },
    { id: 3, parent: 2 },
    { id: 4, parent: 1 },
    { id: 5, parent: null },
  ].map((tag) => [tag.id, tag]),
);

describe('the tree of tags', () => {
  it('knows what is above and below a tag', () => {
    expect(tagPath(tags.get(3) as InTree, tags).map(({ id }) => id)).toEqual([1, 2, 3]);
    expect(tagsBelow(1, tags).sort()).toEqual([2, 3, 4]);
    expect(tagsBelow(5, tags)).toEqual([]);
  });

  it('knows on every level whether a tag is below another one', () => {
    expect([1, 2].map((id) => isBelow(3, id, tags))).toEqual([true, true]);
    expect([3, 4, 5].map((id) => isBelow(3, id, tags))).toEqual([false, false, false]);
    expect(isBelow(99, 1, tags)).toBe(false);
    // The tag above can be private, and damaged data can have a circle.
    const odd = new Map([
      [6, { id: 6, parent: 98 }],
      [7, { id: 7, parent: 8 }],
      [8, { id: 8, parent: 7 }],
    ]);
    expect(isBelow(6, 98, odd)).toBe(true);
    expect(isBelow(7, 5, odd)).toBe(false);
  });

  it('chooses the parents with a tag', () => {
    expect(withTag([5], 3, tags)).toEqual([5, 1, 2, 3]);
    expect(withTag([1, 5], 4, tags)).toEqual([1, 5, 4]);
  });

  it('takes the children away with a tag', () => {
    expect(withoutTag([1, 2, 3, 4, 5], 1, tags)).toEqual([5]);
    expect(withoutTag([1, 2, 3, 4, 5], 2, tags)).toEqual([1, 4, 5]);
  });

  it('takes the parents away that no other tag needs', () => {
    expect(withoutTag([1, 2, 3, 5], 3, tags)).toEqual([5]);
    expect(withoutTag([1, 2, 3, 4], 3, tags)).toEqual([1, 4]);
    expect(withoutTag([1, 4], 4, tags)).toEqual([]);
  });

  it('leaves tags alone that nobody can see', () => {
    expect(withoutTag([1, 2, 99], 2, tags)).toEqual([99]);
    expect(withTag([99], 98, tags)).toEqual([99, 98]);
  });

  it('ends also in damaged data with a circle', () => {
    const circle = new Map<number, InTree>([
      [1, { id: 1, parent: 2 }],
      [2, { id: 2, parent: 1 }],
    ]);
    expect(withTag([], 1, circle)).toEqual([2, 1]);
    expect(withoutTag([1, 2], 1, circle)).toEqual([]);
  });

  it('offers as a parent neither the tag itself nor one below it', () => {
    const idsFor = (id?: number) => possibleParents(tags, id).map((tag) => tag.id);
    expect(idsFor(1)).toEqual([5]);
    expect(idsFor(3)).toEqual([1, 2, 4, 5]);
    expect(idsFor()).toEqual([1, 2, 3, 4, 5]);
  });

  it('offers no parent that brings a tag too deep', () => {
    // A line of five tags, and beside it a tag with another one below it.
    const line = Array.from({ length: mostLevels }, (_, index) => ({ id: index + 1, parent: index || null }));
    const deep = new Map(
      [...line, { id: 10, parent: null }, { id: 11, parent: 10 }].map((tag) => [tag.id, tag]),
    );
    const idsFor = (id?: number) => possibleParents(deep, id).map((tag) => tag.id);
    expect(idsFor()).toEqual([1, 2, 3, 4, 10, 11]);
    expect(idsFor(10)).toEqual([1, 2, 3]);
    expect(idsFor(11)).toEqual([1, 2, 3, 4, 10]);
  });
});

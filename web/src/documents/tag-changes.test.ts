import { describe, expect, it } from 'vitest';
import type { Tag } from '../api/client.ts';
import { compareTags, keepNew, newBelowRemoved, removeNew } from './tag-changes.ts';

/** House > (Rent > 2026, Repairs), Car alone, and Inbox. The tag 99 is private. */
const [house, rent, year, repairs, car, inbox, hidden] = [1, 2, 3, 4, 5, 6, 99];
const tags = new Map<number, Tag>(
  [
    [house, null],
    [rent, house],
    [year, rent],
    [repairs, house],
    [car, null],
    [inbox, null],
  ].map(([id, parent]) => [
    id as number,
    {
      id: id as number,
      name: String(id),
      parent: parent as number | null,
      is_inbox_tag: id === inbox,
      color: '#000000',
      text_color: '#ffffff',
    },
  ]),
);

describe('the tags after a save', () => {
  const compare = (before: number[], shown: number[], after: number[], removesInboxTags = false) =>
    compareTags({ before, shown, after }, tags, removesInboxTags);

  it('are no news when they are what the page showed', () => {
    expect(compare([house, car], [car], [car])).toEqual([]);
    expect(compare([car], [car, house, rent], [rent, house, car])).toEqual([]);
  });

  it('can have one that stays because of a private one', () => {
    expect(compare([house, rent, hidden], [hidden], [house, rent, hidden])).toEqual([
      { way: 'stayed', reason: 'hidden', tags: [house, rent], others: [] },
    ]);
  });

  it('can have one that stays because of a new one below it', () => {
    expect(compare([house, hidden], [hidden, repairs], [house, hidden, repairs])).toEqual([
      { way: 'stayed', reason: 'below', tags: [house], others: [repairs] },
    ]);
  });

  it('can have new ones above a new one', () => {
    expect(compare([car], [car, year], [car, house, rent, year])).toEqual([
      { way: 'added', reason: 'below', tags: [house, rent], others: [year] },
    ]);
  });

  it('can miss one that belongs to a removed one', () => {
    expect(compare([house, rent, repairs, car], [rent, repairs, car], [car])).toEqual([
      { way: 'removed', reason: 'above', tags: [rent, repairs], others: [house] },
    ]);
  });

  it('can miss the inbox, if the user wants that', () => {
    expect(compare([inbox, car], [inbox, car], [car], true)).toEqual([
      { way: 'removed', reason: 'inbox', tags: [inbox], others: [] },
    ]);
  });

  it('have no invented reason', () => {
    expect(compare([inbox, car], [inbox, car], [house])).toEqual([
      { way: 'added', reason: undefined, tags: [house], others: [] },
      { way: 'removed', reason: undefined, tags: [inbox, car], others: [] },
    ]);
    // A private tag explains only why something stays.
    expect(compare([hidden], [hidden], [hidden, house])).toEqual([
      { way: 'added', reason: undefined, tags: [house], others: [] },
    ]);
  });
});

describe('a new tag below a removed one', () => {
  it('is found on each level', () => {
    expect(newBelowRemoved([house, rent, year, car], [year, car], tags)).toEqual({
      tags: [year],
      parents: [house, rent],
    });
  });

  it('is not there after the changes of one user', () => {
    expect(newBelowRemoved([house, rent, car], [house, car], tags)).toBeUndefined();
    expect(newBelowRemoved([car], [house, rent, car], tags)).toBeUndefined();
    expect(newBelowRemoved([house, hidden], [hidden], tags)).toBeUndefined();
  });

  it('stays with the ones above it, or goes with them', () => {
    const found = { tags: [year], parents: [house, rent] };
    expect(keepNew([year, car], found, tags)).toEqual([year, car, house, rent]);
    expect(removeNew([year, car], found, tags)).toEqual([car]);
    // The user has kept the highest one.
    expect(removeNew([house, year, car], { tags: [year], parents: [rent] }, tags)).toEqual([house, car]);
  });
});

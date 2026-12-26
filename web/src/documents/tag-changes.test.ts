import { describe, expect, it } from 'vitest';
import type { Tag } from '../api/client.ts';
import { compareTags, goneWithInbox, keepLeft, leftBelowRemoved, removeLeft } from './tag-changes.ts';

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

/** A tag below the inbox, for the tests that need one. */
const letters = 7;

describe('the tags that go away with the inbox', () => {
  const withLetters = new Map([...tags, [letters, { ...tags.get(car), id: letters, parent: inbox } as Tag]]);
  const gone = (stored: number[], shown: number[]) => goneWithInbox(stored, shown, withLetters);

  it('are the ones below it', () => {
    expect(gone([inbox, letters, car], [inbox, letters, car])).toEqual({ tags: [letters], parents: [inbox] });
    expect(gone([inbox, car], [inbox, car])).toBeUndefined();
    expect(gone([letters, car], [letters, car])).toBeUndefined();
  });

  it('are not the ones that the user has removed or added', () => {
    expect(gone([inbox, letters], [inbox])).toBeUndefined();
    // The server keeps the inbox for the new tag below it.
    expect(gone([inbox, car], [inbox, car, letters])).toBeUndefined();
    expect(gone([car], [car, inbox, letters])).toBeUndefined();
  });
});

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

  it('can miss one below the inbox', () => {
    const withLetters = new Map([
      ...tags,
      [letters, { ...tags.get(car), id: letters, parent: inbox } as Tag],
    ]);
    const request = { before: [inbox, letters, car], shown: [inbox, letters, car], after: [car] };
    expect(compareTags(request, withLetters, true)).toEqual([
      { way: 'removed', reason: 'inbox', tags: [inbox], others: [] },
      { way: 'removed', reason: 'above', tags: [letters], others: [inbox] },
    ]);
  });

  it('have no invented reason', () => {
    expect(compare([inbox, car], [inbox, car], [house])).toEqual([
      { way: 'added', reason: undefined, tags: [house], others: [] },
      { way: 'removed', reason: undefined, tags: [inbox, car], others: [] },
    ]);
    // The user has removed a tag that became private in the meantime.
    expect(compare([hidden, car], [car], [hidden, car])).toEqual([
      { way: 'stayed', reason: undefined, tags: [hidden], others: [] },
    ]);
    // A private tag explains only why something stays.
    expect(compare([hidden], [hidden], [hidden, house])).toEqual([
      { way: 'added', reason: undefined, tags: [house], others: [] },
    ]);
  });
});

describe('a new tag below a removed one', () => {
  it('is found on each level', () => {
    expect(leftBelowRemoved([house, rent, year, car], [year, car], tags)).toEqual({
      tags: [year],
      parents: [house, rent],
      needed: [house, rent],
      areNew: true,
    });
  });

  it('was there before, when a private tag above it goes', () => {
    const [secret, other] = [98, 97];
    const known = new Map(tags).set(car, { ...(tags.get(car) as Tag), parent: secret });
    const left = leftBelowRemoved([secret, other, house, car, rent], [house, car], known);
    // Nobody can say whether the other private tag lies above the first one. The tag with a name does not.
    expect(left).toEqual({ tags: [car], parents: [secret], needed: [secret, other], areNew: false });
    if (!left) return;
    expect(keepLeft([house, car], left, known)).toEqual([house, car, secret, other]);
    expect(removeLeft([house, car], left, known)).toEqual([house]);
  });

  it('is not there after the changes of one user', () => {
    expect(leftBelowRemoved([house, rent, car], [house, car], tags)).toBeUndefined();
    expect(leftBelowRemoved([car], [house, rent, car], tags)).toBeUndefined();
    expect(leftBelowRemoved([house, hidden], [hidden], tags)).toBeUndefined();
  });

  it('stays with the ones above it, or goes with them', () => {
    const found = { tags: [year], parents: [house, rent], needed: [house, rent], areNew: true };
    expect(keepLeft([year, car], found, tags)).toEqual([year, car, house, rent]);
    expect(removeLeft([year, car], found, tags)).toEqual([car]);
    // The user has kept the highest one.
    expect(removeLeft([house, year, car], { ...found, parents: [rent] }, tags)).toEqual([house, car]);
  });
});

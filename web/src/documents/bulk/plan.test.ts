import { describe, expect, it } from 'vitest';
import {
  clickField,
  clickTag,
  clickValue,
  noSteps,
  type Share,
  type Steps,
  shareOf,
  stepOfTag,
  stepOfValue,
} from './plan.ts';

/** 1 is above 2, and 2 is above 3. 4 is another tag below 1. */
const above: [number, number | null][] = [
  [1, null],
  [2, 1],
  [3, 2],
  [4, 1],
  [9, null],
];
const tags = new Map(above.map(([id, parent]) => [id, { id, parent }]));
const shares = (given: Record<number, Share>) => (id: number) => given[id] ?? 'none';
const click = (ids: number[], share: (id: number) => Share) =>
  ids.reduce((steps, id) => clickTag(steps, id, share(id), tags), noSteps);
const effects = (steps: Steps, share: (id: number) => Share) =>
  Object.fromEntries(
    [...tags.keys()].flatMap((id) => {
      const step = stepOfTag(steps, id, share(id), tags);
      return step ? [[id, step]] : [];
    }),
  );

describe('shareOf', () => {
  it('compares the number with the selection', () => {
    expect([undefined, 0, 1, 3].map((count) => shareOf(count, 3))).toEqual(['none', 'none', 'some', 'all']);
  });
});

describe('tags', () => {
  it('goes from "some" to all, to none, and back', () => {
    const share = shares({ 9: 'some' });
    expect(effects(click([9], share), share)).toEqual({ 9: 'add' });
    expect(effects(click([9, 9], share), share)).toEqual({ 9: 'remove' });
    expect(click([9, 9, 9], share).size).toBe(0);
  });

  it('has two states for a tag of all or of no document', () => {
    for (const [state, step] of [
      ['all', 'remove'],
      ['none', 'add'],
    ] as const) {
      const share = shares({ 9: state });
      expect(effects(click([9], share), share)).toEqual({ 9: step });
      expect(click([9, 9], share).size).toBe(0);
    }
  });

  it('adds the tags above, and says nothing where all documents have them', () => {
    const share = shares({ 1: 'all', 2: 'some' });
    const steps = click([3], share);
    expect(effects(steps, share)).toEqual({ 2: 'add', 3: 'add' });
    expect([...steps.keys()]).toEqual([3]);
  });

  it('removes the tags below', () => {
    const share = shares({ 1: 'all', 2: 'some', 3: 'some' });
    expect(effects(click([1], share), share)).toEqual({ 1: 'remove', 2: 'remove', 3: 'remove' });
  });

  it('gives up the removal of a tag when one below it is added', () => {
    const share = shares({ 1: 'all', 4: 'all' });
    expect(effects(click([1, 3], share), share)).toEqual({ 2: 'add', 3: 'add' });
  });

  it('gives up the added tags below a removed one', () => {
    const share = shares({ 1: 'some' });
    expect(effects(click([3, 1], share), share)).toEqual({ 1: 'remove' });
  });

  it('gives up the reason when the user takes back what came from another tag', () => {
    expect(click([3, 2], shares({})).size).toBe(0);
    expect(click([1, 3], shares({ 1: 'all', 2: 'all', 3: 'all' })).size).toBe(0);
  });

  it('keeps what has nothing to do with the click', () => {
    const share = shares({});
    expect(effects(click([9, 3, 2], share), share)).toEqual({ 9: 'add' });
    expect(effects(click([4, 3, 2], share), share)).toEqual({ 1: 'add', 4: 'add' });
  });
});

describe('custom fields', () => {
  it('can set a new value where all documents have the field', () => {
    const add = clickField(noSteps, 1, 'all');
    const remove = clickField(add, 1, 'all');
    expect([add.get(1), remove.get(1), clickField(remove, 1, 'all').size]).toEqual(['add', 'remove', 0]);
  });

  it('removes nothing where no document has the field', () => {
    expect(clickField(clickField(noSteps, 1, 'none'), 1, 'none').size).toBe(0);
  });
});

describe('one value', () => {
  it('chooses one entry, and a click on it takes the choice back', () => {
    expect(clickValue(undefined, 5, 'none')).toBe(5);
    expect(clickValue(5, 6, 'some')).toBe(6);
    expect(clickValue(5, 5, 'none')).toBeUndefined();
    expect(clickValue(5, null, 'none')).toBeNull();
    expect(clickValue(null, null, 'none')).toBeUndefined();
  });

  it('takes the value away that all documents have', () => {
    expect(clickValue(undefined, 5, 'all')).toBeNull();
    expect(clickValue(null, 5, 'all')).toBeUndefined();
    expect(clickValue(6, 5, 'all')).toBeUndefined();
  });

  it('says what happens to each entry', () => {
    expect(stepOfValue(5, 5, 'some')).toBe('add');
    expect(stepOfValue(5, 6, 'some')).toBe('remove');
    expect(stepOfValue(5, 6, 'none')).toBeUndefined();
    expect(stepOfValue(null, 6, 'all')).toBe('remove');
    expect(stepOfValue(undefined, 6, 'all')).toBeUndefined();
  });
});

/** What the user has clicked in the menus for many documents, and what it will do. Nothing here is sent yet. */

import { type InTree, isBelow, type Known } from '../../parts/tag-tree.ts';

/** How many of the selected documents have an entry. */
export type Share = 'all' | 'some' | 'none';

export const shareOf = (count: number | undefined, selected: number): Share => {
  if (!count) return 'none';
  return count < selected ? 'some' : 'all';
};

/** What happens to an entry in all selected documents. */
export type Step = 'add' | 'remove';

/** The clicks of the user, by the IDs. */
export type Steps = ReadonlyMap<number, Step>;

export const noSteps: Steps = new Map();

/**
 * What happens to a tag, also because of another one. An added tag brings all tags above it, and a removed one
 * takes everything below it. The server removes first, so an added tag brings back what it needs.
 */
export function stepOfTag(steps: Steps, id: number, share: Share, tags: Known<InTree>): Step | undefined {
  const has = (step: Step, isRelated: (other: number) => boolean) =>
    [...steps].some(([other, one]) => one === step && (other === id || isRelated(other)));
  if (has('add', (other) => isBelow(other, id, tags))) return share === 'all' ? undefined : 'add';
  if (has('remove', (other) => isBelow(id, other, tags))) return share === 'none' ? undefined : 'remove';
  return undefined;
}

/** One click goes from the present state to "all have it", then to "none has it", and then back. */
const nextStep = (step: Step | undefined, share: Share): Step | undefined => {
  if (step === 'remove') return undefined;
  if (step === 'add') return share === 'none' ? undefined : 'remove';
  return share === 'all' ? 'remove' : 'add';
};

/** The clicks after one more. Two of them never contradict each other. */
export function clickTag(steps: Steps, id: number, share: Share, tags: Known<InTree>): Steps {
  const next = nextStep(stepOfTag(steps, id, share, tags), share);
  const stays = ([other, step]: [number, Step]) => {
    if (other === id) return false;
    // A tag cannot stay below a removed one, and nothing can be removed above an added one.
    if (step === 'add') return next === 'add' || !isBelow(other, id, tags);
    return next === 'remove' || !isBelow(id, other, tags);
  };
  const left = new Map([...steps].filter(stays));
  if (next) left.set(id, next);
  return left;
}

/** A new value for a custom field makes sense also where every document has the field. */
export function clickField(steps: Steps, id: number, share: Share): Steps {
  const step = steps.get(id);
  const left = new Map(steps);
  left.delete(id);
  if (!step) left.set(id, 'add');
  else if (step === 'add' && share !== 'none') left.set(id, 'remove');
  return left;
}

/** The new correspondent, type or storage path. Null takes the value away, and undefined changes nothing. */
export type NewValue = number | null | undefined;

/** Only one entry can be chosen. The one that all documents have goes away with a click. */
export function clickValue(value: NewValue, id: number | null, share: Share): NewValue {
  if (value === id) return undefined;
  if (id === null || share !== 'all') return id;
  // With another choice before, this is the way back.
  return value === undefined ? null : undefined;
}

/** What happens to one entry of such a menu. */
export function stepOfValue(value: NewValue, id: number, share: Share): Step | undefined {
  if (value === undefined) return undefined;
  if (value === id) return share === 'all' ? undefined : 'add';
  return share === 'none' ? undefined : 'remove';
}

/** The IDs with this step. */
export const withStep = (steps: Steps, step: Step): number[] =>
  [...steps].flatMap(([id, one]) => (one === step ? [id] : []));

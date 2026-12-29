import { describe, expect, it } from 'vitest';
import type { Counts, Tag } from '../../api/client.ts';
import { noSharing } from '../../parts/sharing.ts';
import { createLanguage } from '../../text/catalog.ts';
import {
  type BulkMenuName,
  bodyOf,
  effectOf,
  hasOtherTags,
  linesOf,
  mostNames,
  noPlan,
  type Plan,
} from './change.ts';

const language = createLanguage('en-us');
const count = (id: number, document_count: number) => ({ id, document_count });
const counts: Counts = {
  selected_tags: [count(1, 3), count(2, 1), count(3, 0)],
  selected_correspondents: [count(7, 3)],
  selected_document_types: [],
  selected_storage_paths: [],
  selected_custom_fields: [count(5, 2)],
};
const tag = (id: number, name: string, parent: number | null): [number, Tag] => [
  id,
  { id, name, parent, color: '#ffffff', text_color: '#000000', is_inbox_tag: false },
];
const tags = new Map([tag(1, 'House', null), tag(2, 'Kitchen', 1), tag(3, 'Oven', 2), tag(4, 'Car', null)]);

describe('another tree of the tags', () => {
  const removal = new Map([[1, 'remove']] as const);
  const addition = new Map([[4, 'add']] as const);
  const withTags = (...changed: [number, Tag][]) => new Map([...tags, ...changed]);

  it('counts when a tag has come below a removed one, or has left it', () => {
    expect(hasOtherTags(removal, tags, withTags(tag(4, 'Car', 3)))).toBe(true);
    expect(hasOtherTags(removal, tags, withTags(tag(9, 'Sink', 2)))).toBe(true);
    expect(hasOtherTags(removal, tags, withTags(tag(3, 'Oven', null)))).toBe(true);
  });

  it('counts when an added tag brings other ones', () => {
    expect(hasOtherTags(addition, tags, withTags(tag(4, 'Car', 1)))).toBe(true);
  });

  it('does not count when the clicked tags mean the same', () => {
    expect(hasOtherTags(removal, tags, new Map(tags))).toBe(false);
    expect(hasOtherTags(removal, tags, withTags(tag(9, 'Boat', 4), tag(3, 'Oven', 1)))).toBe(false);
    expect(hasOtherTags(addition, tags, withTags(tag(3, 'Oven', null)))).toBe(false);
  });
});

describe('the request', () => {
  it('names the clicked tags and confirms the removals below them', () => {
    const steps = new Map([
      [3, 'add'],
      [4, 'remove'],
    ] as const);
    expect(bodyOf({ kind: 'tag', steps, removed: [4, 8] })).toEqual({
      method: 'modify_tags',
      parameters: { add_tags: [3], remove_tags: [4], expected_removed_tags: [4, 8] },
    });
  });

  it('takes a value away with null', () => {
    expect(bodyOf({ kind: 'storage_path', value: null })).toEqual({
      method: 'set_storage_path',
      parameters: { storage_path: null },
    });
  });

  it('has a value for each added field, also an empty one', () => {
    const added = new Map([
      [5, 7],
      [6, null],
    ]);
    expect(bodyOf({ kind: 'field', added, removed: [8] })).toEqual({
      method: 'modify_custom_fields',
      parameters: { add_custom_fields: { 5: 7, 6: null }, remove_custom_fields: [8] },
    });
  });

  it('takes the owner away only in place of the present access', () => {
    const lists = {
      view: { users: [2], groups: [] },
      change: { users: [], groups: [] },
    };
    const sharing = { ...noSharing, view_users: [2] };
    expect(bodyOf({ kind: 'access', way: 'merge', sharing }).parameters).toEqual({
      set_permissions: lists,
      merge: true,
    });
    expect(bodyOf({ kind: 'access', way: 'replace', sharing }).parameters).toEqual({
      set_permissions: lists,
      owner: null,
      merge: false,
    });
    expect(bodyOf({ kind: 'access', way: 'merge', sharing: { ...sharing, owner: 4 } }).parameters).toEqual({
      set_permissions: lists,
      owner: 4,
      merge: true,
    });
  });
});

const names = new Map([[7, { id: 7, name: 'Bank' }]]);
const itemsOf = (kind: BulkMenuName) => (kind === 'tag' ? tags : names);
/** The sentences for three documents. */
const linesFor = (kind: BulkMenuName, plan: Partial<Plan>, now = counts, seesAll = true) => {
  const effect = effectOf(kind, { ...noPlan, ...plan }, itemsOf(kind), now, 3);
  return (
    effect &&
    linesOf(effect, itemsOf(kind), { ...language, seesAll }).map((line) =>
      line.replace(/[\u2066-\u2069]/g, ''),
    )
  );
};
const add = (id: number) => [id, 'add'] as const;
const remove = (id: number) => [id, 'remove'] as const;

describe('the sentences of the question', () => {
  it('name the tags that come and go with others', () => {
    expect(linesFor('tag', { steps: new Map([add(3)]) })).toEqual(['These tags are added: Kitchen, Oven']);
    expect(linesFor('tag', { steps: new Map<number, 'add' | 'remove'>([remove(1), add(4)]) })).toEqual([
      'This tag is added: Car',
      'These tags are removed: House, Kitchen',
      'This tag lies below and is removed too, from each document that has it: Oven',
    ]);
  });

  it('name the tags below a removed one that no document has yet', () => {
    const now = { ...counts, selected_tags: [count(1, 3), count(2, 0), count(4, 3)] };
    expect(linesFor('tag', { steps: new Map([remove(1)]) }, now)).toEqual([
      'This tag is removed: House',
      'These tags lie below and are removed too, from each document that has one of them: Kitchen, Oven',
    ]);
    expect(linesFor('tag', { steps: new Map([remove(4)]) }, now)).toEqual(['This tag is removed: Car']);
  });

  it('name ten tags at most, with the clicked one among them, and count the others', () => {
    const many = new Map([
      ...tags,
      ...Array.from({ length: 30 }, (_, index) => tag(100 + index, `Bill ${index}`, 4)),
    ]);
    const selected_tags = [count(4, 3), ...Array.from({ length: 12 }, (_, index) => count(100 + index, 1))];
    const effect = effectOf(
      'tag',
      { ...noPlan, steps: new Map([remove(4)]) },
      many,
      { ...counts, selected_tags },
      3,
    );
    const lines = (most?: number) =>
      effect &&
      linesOf(effect, many, { text: language.text, formats: ['en'], seesAll: true, ...(most && { most }) });
    const [removed = '', below = ''] = (lines(mostNames) ?? []).map((line) =>
      line.replace(/[\u2068\u2069]/g, ''),
    );
    expect(removed).toBe(
      'These tags are removed: Bill 0, Bill 1, Bill 2, Bill 3, Bill 4, Bill 5, Bill 6, Bill 7, Bill 8, Car and 3 more',
    );
    expect(below).toMatch(/: Bill 12, Bill 13, .*, Bill 21 and 8 more$/);
    expect(lines()?.join()).toMatch(/Bill 11, Car\W.*Bill 29\W*$/);
  });

  it('say that a tag below can be one that the user may not see', () => {
    const now = { ...counts, selected_tags: [count(4, 3)] };
    expect(linesFor('tag', { steps: new Map([remove(4)]) }, now, false)).toEqual([
      'This tag is removed: Car',
      'If a document would lose a tag you cannot see, the change stops for all documents.',
    ]);
    expect(linesFor('tag', { steps: new Map([add(1)]) }, now, false)).toEqual(['This tag is added: House']);
  });

  it('name the field and its new value', () => {
    const other = { ...counts, selected_correspondents: [count(7, 1)] };
    expect(linesFor('correspondent', { value: 7 }, other)).toEqual(['New value for Correspondent: Bank']);
    expect(linesFor('correspondent', { value: null })).toEqual([
      'Correspondent: the present value is removed.',
    ]);
  });

  it('name a tag that is not in the list yet', () => {
    expect(linesFor('tag', { steps: new Map([add(9)]) })).toHaveLength(1);
  });
});

describe('a plan', () => {
  it.each([
    ['a tag that all have now', 'tag', { steps: new Map([add(1)]) }],
    ['the removal of a tag that none has now', 'tag', { steps: new Map([remove(3)]) }],
    ['the removal of a field that none has now', 'field', { steps: new Map([remove(6)]) }],
    ['a value that all have now', 'correspondent', { value: 7 }],
  ] as const)('has no effect with %s', (_, kind, plan) => {
    expect(linesFor(kind, plan)).toBeUndefined();
  });

  it('sends only what the sentences say', () => {
    const steps = new Map<number, 'add' | 'remove'>([add(4), remove(3)]);
    expect(effectOf('tag', { ...noPlan, steps }, tags, counts, 3)).toEqual({
      kind: 'tag',
      steps: new Map([add(4)]),
      added: [4],
      removed: [],
      below: [],
    });
    const fields = new Map([remove(5), remove(6)]);
    expect(effectOf('field', { ...noPlan, steps: fields }, names, counts, 3)).toEqual({
      kind: 'field',
      added: [],
      removed: [5],
    });
  });
});

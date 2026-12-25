import { describe, expect, it } from 'vitest';
import type { Counts, Tag } from '../../api/client.ts';
import { noSharing } from '../../parts/sharing.ts';
import { createLanguage } from '../../text/catalog.ts';
import { bodyOf, linesOf, noPlan, sharesOf } from './change.ts';

const language = createLanguage('en-us');
const plainLines = (...given: Parameters<typeof linesOf>) =>
  linesOf(...given).map((line) => line.replace(/[\u2066-\u2069]/g, ''));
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

describe('the request', () => {
  it('names only the tags that the user has clicked', () => {
    const steps = new Map([
      [3, 'add'],
      [4, 'remove'],
    ] as const);
    expect(bodyOf({ kind: 'tag', steps })).toEqual({
      method: 'modify_tags',
      parameters: { add_tags: [3], remove_tags: [4] },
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

describe('the sentences of the question', () => {
  it('name the tags that come and go with others', () => {
    const { shareIn } = sharesOf('tag', counts, 3);
    const added = { ...noPlan, steps: new Map([[3, 'add'] as const]) };
    expect(plainLines('tag', added, tags, shareIn, language)).toEqual([
      'These tags are added: Kitchen, Oven',
    ]);
    const removed = { ...noPlan, steps: new Map([[1, 'remove'] as const, [4, 'add'] as const]) };
    expect(plainLines('tag', removed, tags, shareIn, language)).toEqual([
      'This tag is added: Car',
      'These tags are removed: House, Kitchen',
    ]);
  });

  it('name the field and its new value', () => {
    const { shareIn } = sharesOf('correspondent', counts, 3);
    const names = new Map([[7, { id: 7, name: 'Bank' }]]);
    expect(plainLines('correspondent', { ...noPlan, value: 7 }, names, shareIn, language)).toEqual([
      'New value for Correspondent: Bank',
    ]);
    expect(plainLines('correspondent', { ...noPlan, value: null }, names, shareIn, language)).toEqual([
      'Correspondent: the present value is removed.',
    ]);
  });
});

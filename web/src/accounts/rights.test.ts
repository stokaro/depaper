import { expect, test } from 'vitest';
import {
  codesOf,
  inheritedFrom,
  isLocked,
  losesRights,
  pressed,
  type Rights,
  rightSections,
  rowsOf,
  stateOf,
} from './rights.ts';

const rowsWith = (hasHistory: boolean) => rowsOf(rightSections(hasHistory));
const rows = rowsWith(true);
const tags = ['add_tag', 'change_tag', 'delete_tag', 'view_tag'];
const rights = (changes: Partial<Rights>): Rights => ({
  own: [],
  inherited: new Map(),
  isSuperuser: false,
  mayGive: () => true,
  ...changes,
});

test('has a row for each type, and the special ones only with View', () => {
  expect(new Set(rows.map(({ type }) => type)).size).toBe(23);
  expect(rows).toHaveLength(23);
  expect(rows.find(({ type }) => type === 'tag')?.codes).toEqual({
    add: 'add_tag',
    change: 'change_tag',
    delete: 'delete_tag',
    view: 'view_tag',
  });
  expect(rows.slice(-2).map(({ codes }) => codes)).toEqual([
    { view: 'view_global_statistics' },
    { view: 'view_system_monitoring' },
  ]);
  expect(codesOf(rows)).toHaveLength(21 * 4 + 2);
});

test('has no row for the history without one on the server', () => {
  expect(rowsWith(false).map(({ type }) => type)).not.toContain('logentry');
});

test('turns a row on, and off again when all of it is on', () => {
  const some = rights({ own: ['view_document', 'view_tag'] });
  expect(stateOf(some, tags)).toBe('some');
  const all = pressed(some, tags);
  expect(all.toSorted()).toEqual([...tags, 'view_document'].toSorted());
  expect(stateOf(rights({ own: all }), tags)).toBe('all');
  expect(pressed(rights({ own: all }), tags)).toEqual(['view_document']);
});

test('leaves rights alone that no box shows', () => {
  const own = ['view_session', 'view_logentry'];
  const everything = codesOf(rowsWith(false));
  const all = pressed(rights({ own }), everything);
  expect(all).toEqual(expect.arrayContaining(own));
  expect(pressed(rights({ own: all }), everything)).toEqual(own);
});

test('locks what comes from a group, and a press for the row changes only the rest', () => {
  const some = rights({ inherited: new Map([['view_tag', ['Family']]]) });
  expect(isLocked(some, 'view_tag')).toBe(true);
  const own = pressed(some, tags);
  expect(own).toEqual(['add_tag', 'change_tag', 'delete_tag']);
  const all = rights({ ...some, own });
  expect(stateOf(all, tags)).toBe('all');
  expect(pressed(all, tags)).toEqual([]);
});

test('keeps an own right that a group gives too', () => {
  const both = rights({ own: tags, inherited: new Map([['view_tag', ['Family']]]) });
  expect(pressed(both, tags)).toEqual(['view_tag']);
});

test('shows everything as granted and locked for a superuser, and changes nothing', () => {
  const all = rights({ own: ['view_tag'], isSuperuser: true });
  expect(stateOf(all, codesOf(rows))).toBe('all');
  expect(codesOf(rows).every((code) => isLocked(all, code))).toBe(true);
  expect(pressed(all, tags)).toEqual(['view_tag']);
});

test('gives only the rights that the person has, and can take away the others', () => {
  const few = rights({ own: ['delete_tag'], mayGive: (code) => code === 'view_tag' });
  expect(isLocked(few, 'add_tag')).toBe(true);
  expect(isLocked(few, 'delete_tag')).toBe(false);
  const more = pressed(few, tags);
  expect(more.toSorted()).toEqual(['delete_tag', 'view_tag']);
  expect(pressed(rights({ ...few, own: more }), tags)).toEqual([]);
});

test('takes the rights of the groups in the form, with their names', () => {
  const groups = new Map([
    [1, { name: 'Accounting', permissions: ['view_document'] }],
    [2, { name: 'Family', permissions: ['view_document', 'view_tag'] }],
  ]);
  expect(inheritedFrom(groups, [2, 1], ['documents.add_tag'])).toEqual(
    new Map([
      ['view_document', ['Family', 'Accounting']],
      ['view_tag', ['Family']],
    ]),
  );
  expect(inheritedFrom(groups, [], ['documents.add_tag'])).toEqual(new Map());
});

test('takes the stored rights for somebody who may not see the groups', () => {
  expect(inheritedFrom(null, [2], ['documents.view_tag', 'auth.view_user'])).toEqual(
    new Map([
      ['view_tag', []],
      ['view_user', []],
    ]),
  );
});

test('knows when an account loses rights', () => {
  const before = rights({ own: ['view_tag'], inherited: new Map([['view_note', ['Family']]]) });
  expect(losesRights(before, before)).toBe(false);
  expect(losesRights(before, rights({ own: ['view_tag', 'view_note', 'add_tag'] }))).toBe(false);
  expect(losesRights(before, rights({ own: ['view_tag'] }))).toBe(true);
  expect(losesRights(before, rights({ inherited: before.inherited }))).toBe(true);
  expect(losesRights(before, rights({ isSuperuser: true }))).toBe(false);
  // All rights one by one are still less than a superuser has.
  const superuser = rights({ isSuperuser: true });
  expect(losesRights(superuser, rights({ own: codesOf(rows) }))).toBe(true);
  expect(losesRights({ ...superuser, own: ['view_tag'] }, superuser)).toBe(false);
});

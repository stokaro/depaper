import { expect, it } from 'vitest';
import { newObjectAccess } from './new-objects.ts';

it('a new object has the access that the user has chosen', () => {
  const permissions = {
    default_owner: 3,
    default_view_users: [4, '5'],
    default_view_groups: [],
    default_edit_users: null,
    default_edit_groups: [6],
  };
  expect(newObjectAccess({ permissions }, 1)).toEqual({
    owner: 3,
    view_users: [4, 5],
    view_groups: [],
    change_users: [],
    change_groups: [6],
  });
});

it('a new object belongs to its author without a choice, and to nobody only by choice', () => {
  const nobodyElse = { view_users: [], view_groups: [], change_users: [], change_groups: [] };
  expect(newObjectAccess({}, 7)).toEqual({ owner: 7, ...nobodyElse });
  expect(newObjectAccess({ permissions: { default_owner: null } }, 7)).toEqual({
    owner: null,
    ...nobodyElse,
  });
});

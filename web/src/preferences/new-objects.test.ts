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
  expect(newObjectAccess({ permissions })).toEqual({
    owner: 3,
    set_permissions: { view: { users: [4, 5], groups: [] }, change: { users: [], groups: [6] } },
  });
});

it('a new object belongs to its author without a choice, and to nobody only by choice', () => {
  // The server makes the author the owner when the request does not name one.
  expect(newObjectAccess({})).toEqual({});
  expect(newObjectAccess({ permissions: { default_view_users: [] } })).toEqual({});
  expect(newObjectAccess({ permissions: { default_owner: null } })).toEqual({ owner: null });
});

import { describe, expect, it } from 'vitest';
import { isGivenAway, noSharing, readSharing, writeSharing } from './sharing.ts';

describe('the shared access', () => {
  it('has a field for each list', () => {
    const view = { users: [2, 3], groups: [1] };
    const change = { users: [3], groups: [] };
    expect(readSharing({ owner: 1, permissions: { view, change } })).toEqual({
      owner: 1,
      view_users: [2, 3],
      view_groups: [1],
      change_users: [3],
      change_groups: [],
    });
    expect(readSharing({ owner: null })).toEqual(noSharing);
  });

  it('is sent only where the user has changed it', () => {
    expect(writeSharing({})).toEqual({});
    expect(writeSharing({ owner: null })).toEqual({ owner: null });
    expect(writeSharing({ view_users: [] })).toEqual({ set_permissions: { view: { users: [] } } });
    expect(writeSharing({ owner: 2, view_groups: [1], change_users: [3], change_groups: [4] })).toEqual({
      owner: 2,
      set_permissions: { view: { groups: [1] }, change: { users: [3], groups: [4] } },
    });
  });

  it('can end for a user who gives an own object or a free one to somebody else', () => {
    const [me, ben, eve] = [{ id: 1, isSuperuser: false }, 2, 3];
    expect(isGivenAway(me.id, ben, me)).toBe(true);
    expect(isGivenAway(null, ben, me)).toBe(true);
    // Without an owner, everybody has access.
    expect(isGivenAway(me.id, null, me)).toBe(false);
    expect(isGivenAway(null, me.id, me)).toBe(false);
    expect(isGivenAway(me.id, me.id, me)).toBe(false);
    // An administrator keeps the access to everything.
    const administrator = { ...me, isSuperuser: true };
    expect(isGivenAway(me.id, ben, administrator)).toBe(false);
    expect(isGivenAway(null, ben, administrator)).toBe(false);
    // Many objects have no common owner. An administrator changes the owner of somebody else.
    expect(isGivenAway(undefined, ben, me)).toBe(false);
    expect(isGivenAway(ben, eve, me)).toBe(false);
  });
});

import { describe, expect, it } from 'vitest';
import { noSharing, readSharing, writeSharing } from './sharing.ts';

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
});

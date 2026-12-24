import { type Sharing, writeSharing } from '../parts/sharing.ts';
import type { PreferenceStore } from './store.ts';
import { type Json, type Preference, readPreference } from './table.ts';

/** Where the settings keep the owner and the access of new objects. */
export const accessPreferences = {
  owner: 'permissions.default_owner',
  view_users: 'permissions.default_view_users',
  view_groups: 'permissions.default_view_groups',
  change_users: 'permissions.default_edit_users',
  change_groups: 'permissions.default_edit_groups',
} as const satisfies Record<keyof Sharing, Preference>;

export type NewObjectAccess = ReturnType<typeof writeSharing>;

/**
 * The owner and the access that a user wants for new objects. Without a choice of the user it is empty, and the
 * server makes the user the owner.
 */
export function newObjectAccess(preferences: Json): NewObjectAccess {
  const lists = {
    view_users: readPreference(preferences, accessPreferences.view_users),
    view_groups: readPreference(preferences, accessPreferences.view_groups),
    change_users: readPreference(preferences, accessPreferences.change_users),
    change_groups: readPreference(preferences, accessPreferences.change_groups),
  };
  const isShared = Object.values(lists).some((ids) => ids.length > 0);
  const owner = readPreference(preferences, accessPreferences.owner);
  return writeSharing({ ...(owner !== undefined && { owner }), ...(isShared && lists) });
}

/**
 * The same for a request that creates an object. Every page that creates an object with an owner uses it, and
 * only documents do not have it. It asks the server first: the user can have taken the access away from
 * somebody on another device, and a tab that is open for days does not know that.
 */
export async function newestObjectAccess(preferences: PreferenceStore): Promise<NewObjectAccess> {
  await preferences.refresh();
  return newObjectAccess(preferences.current());
}

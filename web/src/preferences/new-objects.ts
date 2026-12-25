import type { Sharing } from '../parts/sharing.ts';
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

/**
 * The owner and the access that a user wants for new objects. Without a choice, the user is the owner, and
 * nobody else has access.
 */
export function newObjectAccess(preferences: Json, myself: number): Sharing {
  // Null is a choice too: no owner.
  const owner = readPreference(preferences, accessPreferences.owner);
  return {
    owner: owner === undefined ? myself : owner,
    view_users: readPreference(preferences, accessPreferences.view_users),
    view_groups: readPreference(preferences, accessPreferences.view_groups),
    change_users: readPreference(preferences, accessPreferences.change_users),
    change_groups: readPreference(preferences, accessPreferences.change_groups),
  };
}

/**
 * The same for a request that creates an object. Every page that creates an object with an owner uses it, and
 * only documents do not have it. It asks the server first: the user can have taken the access away from
 * somebody on another device, and a tab that is open for days does not know that.
 */
export async function newestObjectAccess(preferences: PreferenceStore, myself: number): Promise<Sharing> {
  await preferences.refresh();
  return newObjectAccess(preferences.current(), myself);
}

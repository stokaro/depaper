/** Who owns an object and who else may use it, as the fields of a form. */

import type { Typed } from './choice-fields.tsx';

export interface Sharing {
  owner: number | null;
  view_users: number[];
  view_groups: number[];
  change_users: number[];
  change_groups: number[];
}

export const noSharing: Sharing = {
  owner: null,
  view_users: [],
  view_groups: [],
  change_users: [],
  change_groups: [],
};

/**
 * Whether this change gives an own object, or one without an owner, to somebody else. The user can then lose
 * the own access, unless they are an administrator, who sees and changes everything. This says only what can
 * happen, and the server decides.
 */
export const isGivenAway = (
  stored: number | null | undefined,
  next: number | null,
  myself: { id: number; isSuperuser: boolean },
): boolean =>
  !myself.isSuperuser && (stored === null || stored === myself.id) && next !== null && next !== myself.id;

/** Names that are no choice yet, by their fields. Nothing can be saved as long as there is one. */
export type SharingTyped = Partial<Record<keyof Sharing, Typed>>;

interface Holders {
  users: number[];
  groups: number[];
}

/** The form of the API, as an answer with `full_perms` has it. */
export interface StoredSharing {
  owner: number | null;
  permissions?: { view: Holders; change: Holders } | undefined;
}

export const readSharing = ({ owner, permissions }: StoredSharing): Sharing => ({
  owner,
  view_users: permissions?.view.users ?? [],
  view_groups: permissions?.view.groups ?? [],
  change_users: permissions?.change.users ?? [],
  change_groups: permissions?.change.groups ?? [],
});

/** The body of a request with only these fields. The server leaves everything else as it is. */
export function writeSharing(changes: Partial<Sharing>) {
  const { owner, view_users, view_groups, change_users, change_groups } = changes;
  const holders = (users: number[] | undefined, groups: number[] | undefined) =>
    (users || groups) && { ...(users && { users }), ...(groups && { groups }) };
  const view = holders(view_users, view_groups);
  const change = holders(change_users, change_groups);
  return {
    ...(owner !== undefined && { owner }),
    ...((view || change) && { set_permissions: { ...(view && { view }), ...(change && { change }) } }),
  };
}

import type { People } from '../parts/people.ts';
import type { Sharing } from '../parts/sharing.ts';

/** So many names stand in a sentence. */
const mostNames = 10;

/**
 * The users and groups who lose an object with its deletion, besides this user. `others` is the number of the ones
 * without a name here: this user may not see them, or there are too many.
 */
export function losersOf(
  { owner, view_users, change_users, view_groups, change_groups }: Sharing,
  { users, groups, myself }: Pick<People, 'users' | 'groups' | 'myself'>,
): { names: string[]; others: number } {
  const userIds = new Set([...(owner === null ? [] : [owner]), ...view_users, ...change_users]);
  userIds.delete(myself.id);
  const groupIds = new Set([...view_groups, ...change_groups]);
  const names = [
    ...[...userIds].flatMap((id) => users?.get(id)?.name ?? []),
    ...[...groupIds].flatMap((id) => groups?.get(id)?.name ?? []),
  ];
  const shown = names.slice(0, mostNames);
  return { names: shown, others: userIds.size + groupIds.size - shown.length };
}

import { useQuery } from '@tanstack/react-query';
import type { Myself, Name, Person } from '../api/client.ts';
import { groupsQuery, ownersQuery } from '../api/queries.ts';
import { nameOfUser } from '../api/user-names.ts';
import { may } from '../pages/table.ts';
import { useMyself } from '../start/app.tsx';

/** Null means that this user may not see the list, and undefined that it is still on its way. */
type Known<Item extends Name> = ReadonlyMap<number, Item> | null | undefined;

export interface People {
  users: Known<Person>;
  groups: Known<Name>;
  myself: Person & { isSuperuser: boolean };
  failed: { error: unknown; again: () => void } | undefined;
}

/** Which of the lists this user may not see. */
export function unseenLists({ users, groups }: People): 'users' | 'groups' | 'both' | undefined {
  if (users === null) return groups === null ? 'both' : 'users';
  return groups === null ? 'groups' : undefined;
}

export const nameOfMyself = ({ user }: Myself): Person => ({
  id: user.id,
  name: nameOfUser(user),
  username: user.username,
});

/** The users and groups that can get access. They are loaded while a form needs them. */
export function usePeople(isNeeded = true): People {
  const myself = useMyself();
  const [seesUsers, seesGroups] = [may(myself, 'view_user'), may(myself, 'view_group')];
  const users = useQuery({ ...ownersQuery, enabled: isNeeded && seesUsers });
  const groups = useQuery({ ...groupsQuery, enabled: isNeeded && seesGroups });
  const broken = [users, groups].filter(({ isError }) => isError);
  return {
    users: seesUsers ? users.data : null,
    groups: seesGroups ? groups.data : null,
    myself: { ...nameOfMyself(myself), isSuperuser: myself.user.is_superuser },
    failed: broken.length
      ? { error: broken[0]?.error, again: () => broken.forEach((query) => void query.refetch()) }
      : undefined,
  };
}

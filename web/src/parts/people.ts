import { type UseQueryResult, useQuery } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';
import type { Myself, Name, Person } from '../api/client.ts';
import { groupsQuery, ownersQuery } from '../api/queries.ts';
import { nameOfUser } from '../api/user-names.ts';
import { may } from '../pages/table.ts';
import { useMyself } from '../start/app.tsx';
import type { Sharing } from './sharing.ts';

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

/**
 * The users and groups that can get access. They are loaded while a form needs them. Somebody in `shown` can be
 * newer than these lists. So this asks for them once more before it calls somebody private.
 */
export function usePeople(
  isNeeded = true,
  shown: readonly (Sharing | undefined)[] = [],
  ownerOnPage?: number | null,
): People {
  const myself = useMyself();
  const [seesUsers, seesGroups] = [may(myself, 'view_user'), may(myself, 'view_group')];
  const users = useQuery({ ...ownersQuery, enabled: isNeeded && seesUsers });
  const groups = useQuery({ ...groupsQuery, enabled: isNeeded && seesGroups });
  /** Nobody is asked for twice. The user may not see all of them. */
  const asked = useRef(new Set<string>());
  useEffect(() => {
    const refresh = (
      { data, isFetching, refetch }: UseQueryResult<ReadonlyMap<number, unknown>>,
      kind: string,
      idsOf: (sharing: Sharing) => (number | null)[],
    ) => {
      if (!isNeeded || !data || isFetching) return;
      const missing = shown
        .flatMap((sharing) => (sharing ? idsOf(sharing) : []))
        .filter((id) => id !== null && !data.has(id))
        .map((id) => `${kind} ${id}`);
      if (missing.every((one) => asked.current.has(one))) return;
      for (const one of missing) asked.current.add(one);
      refetch();
    };
    // The document page already refreshes the name of its owner after a live change.
    refresh(users, 'user', ({ owner, view_users, change_users }) =>
      [owner, ...view_users, ...change_users].filter((id) => id !== ownerOnPage),
    );
    refresh(groups, 'group', ({ view_groups, change_groups }) => [...view_groups, ...change_groups]);
  }, [isNeeded, shown, users, groups, ownerOnPage]);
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

import type { Person } from './client.ts';

interface User {
  id: number;
  username: string;
  first_name?: string;
  last_name?: string;
}

/** The full name, or the user name of somebody without one. */
export const nameOfUser = (user: Omit<User, 'id'>): string =>
  [user.first_name, user.last_name].filter(Boolean).join(' ') || user.username;

/**
 * The names of all users by their IDs. Two people with the same name also show their user names, so that
 * nobody shares something with the wrong one.
 */
export function namesOfUsers(users: readonly User[]): Map<number, Person> {
  const counts = new Map<string, number>();
  for (const user of users) counts.set(nameOfUser(user), (counts.get(nameOfUser(user)) ?? 0) + 1);
  const nameOf = (user: User) => {
    const name = nameOfUser(user);
    return (counts.get(name) ?? 0) > 1 && name !== user.username ? `${name} (${user.username})` : name;
  };
  return new Map(
    users.map((user) => [user.id, { id: user.id, name: nameOf(user), username: user.username }]),
  );
}

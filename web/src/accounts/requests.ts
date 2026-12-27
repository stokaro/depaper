import { type QueryClient, queryOptions } from '@tanstack/react-query';
import { allPages } from '../api/all-pages.ts';
import { api, body, RequestError } from '../api/client.ts';
import { groupsQuery, myselfQuery, ownersQuery } from '../api/queries.ts';
import type { components } from '../api/schema.ts';

type Schemas = components['schemas'];
export type User = Schemas['User'];
export type Group = Schemas['Group'];
export type UserChange = Schemas['PatchedUserRequest'];

/** All accounts with their rights, sorted by the user name. The key begins like the one of the names. */
export const accountsQuery = queryOptions({
  queryKey: [...ownersQuery.queryKey, 'accounts'],
  queryFn: () => allPages(async (query) => body(await api.GET('/api/users/', { params: { query } }))),
});

export const readUser = async (id: number): Promise<User> =>
  body(await api.GET('/api/users/{id}/', { params: { path: { id } } }));

/** Without the right to view users, the answer has only the ID. */
export const createUser = async (user: Schemas['UserRequest']): Promise<{ id: number }> =>
  body(await api.POST('/api/users/', { body: user }));

export const changeUser = async (id: number, change: UserChange): Promise<{ id: number }> =>
  body(await api.PATCH('/api/users/{id}/', { params: { path: { id } }, body: change }));

export const readGroup = async (id: number): Promise<Group> =>
  body(await api.GET('/api/groups/{id}/', { params: { path: { id } } }));

export const createGroup = async (group: Schemas['GroupRequest']): Promise<{ id: number }> =>
  body(await api.POST('/api/groups/', { body: group }));

export const changeGroup = async (
  id: number,
  change: Schemas['PatchedGroupRequest'],
): Promise<{ id: number }> =>
  body(await api.PATCH('/api/groups/{id}/', { params: { path: { id } }, body: change }));

export type AccountKind = 'user' | 'group';

/** Somebody else can be faster. Then the account is gone too, and that is what the user wants. */
export async function deleteAccount(kind: AccountKind, id: number): Promise<void> {
  const params = { path: { id } };
  const answer =
    kind === 'user'
      ? await api.DELETE('/api/users/{id}/', { params })
      : await api.DELETE('/api/groups/{id}/', { params });
  if (answer.response.status !== 404) body(answer);
}

/** The next sign-in of this user needs only the password. It is off already if the server finds none. */
export async function turnOffSecondFactor(id: number): Promise<void> {
  try {
    body(await api.POST('/api/users/{id}/deactivate_totp/', { params: { path: { id } } }));
  } catch (error) {
    if (!(error instanceof RequestError && error.kind === 'missing')) throw error;
  }
}

/** The lists, the names in all fields, and what the person at the screen may do. */
export function loadAccountsAgain(queries: QueryClient): Promise<unknown> {
  for (const key of ['documents', 'document']) void queries.invalidateQueries({ queryKey: [key] });
  return Promise.all(
    [ownersQuery.queryKey, groupsQuery.queryKey, myselfQuery.queryKey].map((queryKey) =>
      queries.invalidateQueries({ queryKey }),
    ),
  );
}

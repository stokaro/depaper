import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';

type Schemas = components['schemas'];
export type User = Schemas['User'];
export type Group = Schemas['Group'];

const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const refused = (field: string, reason: string) => json({ [field]: [reason] }, 400);
const forbidden = (detail: string) => json({ detail }, 403);

const account = (id: number, username: string, first_name = '', last_name = ''): User => ({
  id,
  username,
  first_name,
  last_name,
  email: '',
  password: '**********',
  date_joined: '2026-01-01T00:00:00Z',
  is_staff: false,
  is_active: true,
  is_superuser: false,
  groups: [],
  user_permissions: [],
  inherited_permissions: [],
  is_mfa_enabled: false,
});

/** One user has a right that the interface does not know, as an archive from another program can have it. */
export const createAccounts = (): Pick<Archive, 'users' | 'groups'> => ({
  users: [
    { ...account(1, 'anna', 'Anna', 'Example'), is_staff: true, is_superuser: true },
    { ...account(2, 'bert'), groups: [2], user_permissions: ['view_uisettings', 'view_session'] },
    { ...account(3, 'office', 'Clara', 'Birch'), is_active: false, is_mfa_enabled: true },
  ],
  groups: [
    { id: 1, name: 'Accounting', permissions: ['view_document', 'change_document'] },
    { id: 2, name: 'Family', permissions: ['view_document', 'view_tag'] },
  ],
});

interface Reader {
  id: number;
  /** Nothing for a superuser. */
  rights: string[] | undefined;
}

type ListAnswer = (results: unknown[], url: URL) => Response;

const kindOf = { users: 'user', groups: 'group' } as const;
const actionOf: Record<string, string> = { GET: 'view', POST: 'add', PATCH: 'change', DELETE: 'delete' };

/** The rules of the server that the pages meet. The tests of the server look at all of them. */
export async function answerAccounts(
  archive: Archive,
  resource: 'users' | 'groups',
  id: number | undefined,
  action: string | undefined,
  request: Request,
  { rights }: Reader,
  list: ListAnswer,
): Promise<Response> {
  const withGroups = (user: User): User => {
    const codes = archive.groups.filter((group) => user.groups.includes(group.id));
    const inherited = new Set(codes.flatMap(({ permissions }) => permissions));
    return { ...user, inherited_permissions: [...inherited].map((code) => `documents.${code}`) };
  };
  const { method } = request;
  if (action === 'deactivate_totp') {
    if (rights) return forbidden('Only a superuser can turn off the second factor of another account.');
    const user = archive.users.find((one) => one.id === id);
    if (!user?.is_mfa_enabled) return json({ detail: 'Not found.' }, 404);
    user.is_mfa_enabled = false;
    return json(true);
  }
  // The names of the users stand everywhere, and most tests with fewer rights do not list this one.
  if (method !== 'GET' && rights?.includes(`${actionOf[method]}_${kindOf[resource]}`) === false)
    return forbidden('You do not have the right to do this.');
  const byName = <Item extends object>(items: Item[], nameOf: (item: Item) => string) =>
    [...items].sort((one, other) => nameOf(one).localeCompare(nameOf(other)));
  if (method === 'GET' && id === undefined) {
    return resource === 'users'
      ? list(byName(archive.users, (user) => user.username).map(withGroups), new URL(request.url))
      : list(
          byName(archive.groups, (group) => group.name),
          new URL(request.url),
        );
  }

  const old = archive[resource].find((one) => one.id === id);
  if (id !== undefined && !old) return json({ detail: 'Not found.' }, 404);
  const isProtected = rights && old && 'is_superuser' in old && old.is_superuser;
  if (method === 'GET') return json(old && 'username' in old ? withGroups(old) : old);
  if (isProtected) return forbidden('Only a superuser can change or delete a superuser.');
  if (method === 'DELETE') {
    const owned = archive.documents.filter(({ owner }) => resource === 'users' && owner === id).length;
    if (owned) return refused('error', `This user owns objects: document (${owned}).`);
    if (resource === 'users') archive.users = archive.users.filter((one) => one.id !== id);
    else archive.groups = archive.groups.filter((one) => one.id !== id);
    return new Response(null, { status: 204 });
  }

  const sent = (await request.json()) as Partial<User> & Partial<Group>;
  const added = [...(sent.user_permissions ?? []), ...(sent.permissions ?? [])];
  const before: readonly string[] = old
    ? 'permissions' in old
      ? old.permissions
      : old.user_permissions
    : [];
  const lacking = added.find((code) => rights && !rights.includes(code) && !before.includes(code));
  if (lacking) return forbidden(`You cannot give the permission ${lacking}, because you lack it.`);
  const next = Math.max(0, ...archive[resource].map((one) => one.id)) + 1;
  if (resource === 'groups') {
    if (archive.groups.some(({ id: other, name }) => other !== id && name === sent.name))
      return refused('name', 'Another group has this name.');
    const group: Group = { ...((old as Group) ?? { id: next, name: '', permissions: [] }), ...sent };
    archive.groups = [...archive.groups.filter((one) => one.id !== group.id), group];
    return json(group, old ? 200 : 201);
  }
  const present = (old as User) ?? account(next, '');
  const { password, ...others } = sent;
  const user: User = { ...present, ...others };
  if (rights && (user.is_superuser !== present.is_superuser || user.is_staff !== present.is_staff))
    return forbidden('Only a superuser can change who is a superuser or staff.');
  if (archive.users.some(({ id: other, username }) => other !== id && username === user.username))
    return refused('username', 'Another user has this name.');
  if (password && password.length < 8) return refused('password', 'A password needs at least 8 characters.');
  archive.users = [...archive.users.filter((one) => one.id !== user.id), user];
  return json(withGroups(user), old ? 200 : 201);
}

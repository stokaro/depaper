/** The tags, correspondents, document types and storage paths of the synthetic archive. */

import type { components } from '../src/api/schema.ts';
import { type Archive, textColorOn } from './archive.ts';
import { accessOf, nobody } from './changes.ts';

type Schemas = components['schemas'];
type Sharing = Schemas['TagRequest']['set_permissions'];
/** One type for all kinds. Only a tag has a color, and only a storage path has a template. */
type Label = Schemas['Correspondent'] &
  Partial<Pick<Schemas['Tag'], 'color' | 'parent' | 'is_inbox_tag'> & Pick<Schemas['StoragePath'], 'path'>>;
type Change = Partial<Omit<Label, 'permissions'>> & {
  set_permissions?: Sharing;
  expected?: Record<string, unknown>;
};

interface Reader {
  id: number;
  /** Missing for an administrator. */
  rights: string[] | undefined;
}

const kinds = {
  correspondents: { list: 'correspondents', right: 'correspondent', of: 'correspondent' },
  document_types: { list: 'documentTypes', right: 'documenttype', of: 'document_type' },
  storage_paths: { list: 'storagePaths', right: 'storagepath', of: 'storage_path' },
  tags: { list: 'tags', right: 'tag', of: undefined },
} as const;
type Kind = keyof typeof kinds;

export const isLabelKind = (name: string | undefined): name is Kind => Object.hasOwn(kinds, name ?? '');

const mostLevels = 5;
const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const missing = (): Response => json({ detail: 'Not found.' }, 404);
const forbidden = (reason: string): Response => json({ detail: reason }, 403);
const refused = (reason: string, field = 'non_field_errors'): Response => json({ [field]: [reason] }, 400);

/** The file name that a document gets from a template. This knows a few fields, and no language around them. */
function fileName(archive: Archive, template: string, document: Archive['documents'][number]): string | null {
  const nameOf = (list: readonly { id: number; name: string }[], id: number | null) =>
    list.find((one) => one.id === id)?.name ?? '-none-';
  const fields: Record<string, string> = {
    title: document.title,
    created_year: document.created.slice(0, 4),
    correspondent: nameOf(archive.correspondents, document.correspondent),
    document_type: nameOf(archive.documentTypes, document.document_type),
  };
  let isWrong = false;
  const name = template.replace(/{{ (\w+) }}/g, (_, field: string) => {
    isWrong ||= !Object.hasOwn(fields, field);
    return fields[field]?.replaceAll('/', '-') ?? '';
  });
  if (isWrong || /[{}]/.test(name) || name.split('/').includes('..')) return null;
  return name && `${name}.pdf`;
}

/** `POST /api/storage_paths/test/` */
async function tryTemplate(archive: Archive, request: Request): Promise<Response> {
  const { path, document: id } = (await request.json()) as Schemas['StoragePathTestRequest'];
  const document = archive.documents.find((one) => one.id === id);
  if (!document) return refused('This object does not exist.', 'document');
  return json(fileName(archive, path, document));
}

/** Everything that the lists of labels and their dialogs do. `answerList` cuts the result into pages. */
export async function answerLabels(
  archive: Archive,
  kind: Kind,
  id: string | undefined,
  request: Request,
  { id: reader, rights }: Reader,
  answerList: (results: unknown[], url: URL, more?: object) => Response,
): Promise<Response> {
  const url = new URL(request.url);
  const { searchParams: query } = url;
  const asks = (name: string) => query.get(name) === 'true';
  const { right, of } = kinds[kind];
  const labels: Label[] = archive[kinds[kind].list];
  const mayDo = (action: string) => !rights || rights.includes(`${action}_${right}`);
  const access = (label: Label) => accessOf(label, reader, rights, right);
  const seen = labels.filter((label) => access(label).view);
  const { compare } = new Intl.Collator('en');

  const documentsOf = (label: Label) =>
    archive.documents.filter((document) =>
      of ? document[of] === label.id : document.tags.includes(label.id),
    );
  const childrenOf = (label: Label, all = labels) => all.filter(({ parent }) => parent === label.id);
  const below = (label: Label): Label[] => childrenOf(label).flatMap((child) => [child, ...below(child)]);
  const levelOf = (label: Label | undefined): number =>
    label ? 1 + levelOf(labels.find((one) => one.id === label.parent)) : 0;
  const heightOf = (label: Label): number => 1 + Math.max(0, ...childrenOf(label).map(heightOf));

  /** A count takes its time, so only the page of the labels asks for the fields of each one. */
  const counts = new Map<number, number>();
  if (request.method === 'GET') {
    for (const document of archive.documents)
      for (const one of of ? [document[of]] : document.tags)
        if (one) counts.set(one, (counts.get(one) ?? 0) + 1);
  }
  const lastOf = (label: Label) =>
    documentsOf(label)
      .map(({ created }) => created)
      .sort()
      .at(-1) ?? null;
  const compareBy: Record<string, (one: Label, other: Label) => number> = {
    name: (one, other) => compare(one.name, other.name),
    matching_algorithm: (one, other) => one.matching_algorithm - other.matching_algorithm,
    document_count: (one, other) => (counts.get(one.id) ?? 0) - (counts.get(other.id) ?? 0),
    color: (one, other) => compare(one.color ?? '', other.color ?? ''),
    path: (one, other) => compare(one.path ?? '', other.path ?? ''),
    last_correspondence: (one, other) => compare(lastOf(one) ?? '', lastOf(other) ?? ''),
  };
  const sorted = (list: Label[]) => {
    const ordering = query.get('ordering') || 'name';
    const by = compareBy[ordering.replace('-', '')] ?? (() => 0);
    const way = ordering.startsWith('-') ? -1 : 1;
    return list.toSorted((one, other) => by(one, other) * way || one.id - other.id);
  };
  const shown = (label: Label): object => {
    const { permissions = nobody, ...answered } = label;
    return {
      ...answered,
      document_count: counts.get(label.id) ?? 0,
      ...(kind === 'tags' && { children: sorted(childrenOf(label, seen)).map(shown) }),
      ...(kind === 'correspondents' && asks('last_correspondence') && { last_correspondence: lastOf(label) }),
      ...(asks('full_perms') && { permissions }),
      ...(asks('user_access') && { user_access: access(label) }),
    };
  };

  /** Why the server refuses this label, or nothing. */
  const problemOf = (label: Label): Response | undefined => {
    if (!label.name.trim()) return refused('This field must not be empty.', 'name');
    const isTaken = labels.some(
      ({ id: other, name, owner }) => other !== label.id && name === label.name && owner === label.owner,
    );
    if (isTaken) return json({ error: 'An object with this name and this owner exists already.' }, 400);
    if (label.matching_algorithm === 4) {
      try {
        new RegExp(label.match);
      } catch {
        return refused('This is not a regular expression that Depaper can use.', 'match');
      }
    }
    if (label.color !== undefined && !/^#[\da-f]{6}$/i.test(label.color))
      return refused('A color has the form #RRGGBB, for example #a6cee3.', 'color');
    if (label.path !== undefined) {
      const [document] = archive.documents;
      if (!label.path.trim()) return refused('This field must not be empty.', 'path');
      if (document && fileName(archive, label.path, document) === null)
        return refused('This template has a mistake.', 'path');
    }
    if (label.parent == null) return undefined;
    if (label.parent === label.id) return refused('A tag cannot be its own parent.', 'parent');
    if (below(label).some((one) => one.id === label.parent))
      return refused('The parent is below this tag.', 'parent');
    if (levelOf(labels.find((one) => one.id === label.parent)) + heightOf(label) > mostLevels)
      return refused(`Tags can have at most ${mostLevels} levels.`, 'parent');
    return undefined;
  };
  const changed = (
    label: Label,
    { set_permissions: shared, expected: _expected, ...fields }: Change,
  ): Label => {
    const { view, change } = label.permissions ?? nobody;
    const next = { ...label, ...fields, id: label.id } as Label;
    const permissions = {
      view: { ...view, ...shared?.view },
      change: { ...change, ...shared?.change },
    } as Label['permissions'];
    return {
      ...next,
      ...(permissions && { permissions }),
      ...(next.color && { text_color: textColorOn(next.color) }),
    };
  };
  const remove = (gone: ReadonlySet<number>) => {
    labels.splice(0, labels.length, ...labels.filter((label) => !gone.has(label.id)));
    for (const document of archive.documents) {
      if (of && gone.has(document[of] ?? 0)) document[of] = null;
      if (!of) document.tags = document.tags.filter((tag) => !gone.has(tag));
    }
  };

  if (id === 'test' && kind === 'storage_paths') return tryTemplate(archive, request);
  if (!id && request.method === 'POST') {
    if (!mayDo('add')) return forbidden(`This needs the permission add_${right}.`);
    const first: Label = {
      id: Math.max(0, ...labels.map((label) => label.id)) + 1,
      name: '',
      slug: '',
      match: '',
      matching_algorithm: 1,
      is_insensitive: true,
      owner: reader,
      user_can_change: true,
      ...(kind === 'tags' && { color: '#a6cee3', parent: null, is_inbox_tag: false, children: [] }),
      ...(kind === 'storage_paths' && { path: '' }),
    };
    const label = changed(first, (await request.json()) as Change);
    const problem = problemOf(label);
    if (problem) return problem;
    labels.push(label);
    return json({ ...label, permissions: undefined }, 201);
  }
  if (!id) {
    const words = (query.get('name__icontains') ?? '').toLowerCase();
    const found = sorted(seen.filter(({ name }) => name.toLowerCase().includes(words)));
    if (!asks('is_top')) return answerList(found.map(shown), url);
    const lower = new Set(found.flatMap((label) => below(label)));
    const top = found.filter((label) => !lower.has(label));
    const all = new Set(top.flatMap((label) => [label, ...below(label)]).filter((one) => seen.includes(one)));
    return answerList(top.map(shown), url, { display_count: all.size });
  }
  const place = labels.findIndex((label) => label.id === Number(id));
  const label = labels[place];
  if (!label || !access(label).view) return missing();
  if (request.method === 'DELETE') {
    if (!access(label).delete) return forbidden('Your rights for this object do not allow this.');
    if (below(label).some((one) => !access(one).delete))
      return forbidden('Below this tag are tags of other users that you cannot delete. Nothing was deleted.');
    remove(new Set([label, ...below(label)].map((one) => one.id)));
    return new Response(null, { status: 204 });
  }
  if (request.method === 'PATCH') {
    const change = (await request.json()) as Change;
    const isShared = 'owner' in change || 'set_permissions' in change;
    if (!access(label).change || (isShared && !access(label).share))
      return forbidden('Your rights for this object do not allow this.');
    if (change.expected) {
      if (change.expected.set_permissions && !access(label).share)
        return forbidden('Your rights for this object do not allow this.');
      const current = { ...label, set_permissions: label.permissions ?? nobody };
      if (!matches(current, change.expected))
        return json({ detail: 'Somebody else has changed this entry.' }, 409);
    }
    const next = changed(label, change);
    const problem = problemOf(next);
    if (problem) return problem;
    labels[place] = next;
    return json(shown(next));
  }
  return json(shown(label));
}

function matches(stored: unknown, expected: unknown): boolean {
  if (
    stored &&
    expected &&
    typeof stored === 'object' &&
    typeof expected === 'object' &&
    !Array.isArray(expected)
  ) {
    return Object.entries(expected).every(([name, value]) =>
      matches((stored as Record<string, unknown>)[name], value),
    );
  }
  return JSON.stringify(stored) === JSON.stringify(expected);
}

/** One change of many labels. It happens for all of them, or for none. */
export async function changeMany(archive: Archive, request: Request, { id: reader, rights }: Reader) {
  const body = (await request.json()) as Schemas['BulkEditObjectsRequest'];
  const { right, list, of } = kinds[body.object_type];
  const labels: Label[] = archive[list];
  const access = (label: Label) => accessOf(label, reader, rights, right);
  const chosen = labels.filter((label) => body.objects?.includes(label.id) && access(label).view);
  if (!chosen.length || chosen.length !== body.objects?.length)
    return refused('The list names an object that does not exist, or that you cannot see.');
  const isRefused = (label: Label) => !access(label)[body.operation === 'delete' ? 'delete' : 'share'];
  const isOver = 'Your rights for one of these objects do not allow this. Nothing was changed.';
  if (chosen.some(isRefused)) return forbidden(isOver);
  const answer = (ids: number[]) => json({ result: 'OK', changed_ids: ids, hidden_ids: [] });
  if (body.operation === 'delete') {
    const gone = new Set(chosen.map(({ id }) => id));
    for (let size = 0; size !== gone.size; ) {
      size = gone.size;
      for (const { id, parent } of labels) if (parent && gone.has(parent)) gone.add(id);
    }
    if (labels.some((label) => gone.has(label.id) && isRefused(label)))
      return forbidden(
        'Below one of these tags is a tag of another user, and your rights for it do not allow this. Nothing was changed.',
      );
    if (body.expected_ids && ![...gone].every((id) => body.expected_ids?.includes(id)))
      return json({ detail: 'The deletion would take an object that is not in `expected_ids`.' }, 409);
    labels.splice(0, labels.length, ...labels.filter(({ id }) => !gone.has(id)));
    for (const document of archive.documents) {
      if (of && gone.has(document[of] ?? 0)) document[of] = null;
      if (!of) document.tags = document.tags.filter((tag) => !gone.has(tag));
    }
    return answer([...gone]);
  }
  for (const label of chosen) {
    const before = label.permissions ?? nobody;
    const joined = (way: 'view' | 'change') => ({
      users: [
        ...new Set([...(body.merge ? before[way].users : []), ...(body.permissions?.[way]?.users ?? [])]),
      ],
      groups: [
        ...new Set([...(body.merge ? before[way].groups : []), ...(body.permissions?.[way]?.groups ?? [])]),
      ],
    });
    label.permissions = { view: joined('view'), change: joined('change') };
    if (body.owner !== undefined && (!body.merge || label.owner === null)) label.owner = body.owner;
  }
  return answer(chosen.map(({ id }) => id));
}

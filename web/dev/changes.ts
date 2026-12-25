/**
 * The rules of the server for a changed document that the interface shows at once: the numbers, the tags with
 * their parents, the custom fields and the shared access. The real server has more (docs/documents.md).
 */

import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';

type Schemas = components['schemas'];
export type Document = Schemas['Document'];
type Change = Partial<Document> & {
  remove_inbox_tags?: boolean;
  remove_tags?: number[];
  set_permissions?: { [way in 'view' | 'change']?: { users?: number[]; groups?: number[] } };
};

const changeable = [
  'title',
  'created',
  'correspondent',
  'document_type',
  'storage_path',
  'archive_serial_number',
  'content',
  'owner',
  'custom_fields',
];

/** The tag itself and everything below it. */
const withChildren = (tags: Archive['tags'], id: number): number[] => [
  id,
  ...tags.filter(({ parent }) => parent === id).flatMap((child) => withChildren(tags, child.id)),
];

/** A new tag brings its parents, and one that goes away takes its children with it. */
function tagsAfter(tags: Archive['tags'], before: number[], after: number[], unwanted: number[]): number[] {
  const gone = [...before.filter((id) => !after.includes(id)), ...unwanted].flatMap((id) =>
    withChildren(tags, id),
  );
  const above = (id: number): number[] => {
    const parent = tags.find((tag) => tag.id === id)?.parent;
    return parent ? [parent, ...above(parent)] : [];
  };
  const kept = after.filter((id) => !gone.includes(id));
  return [...new Set(kept.flatMap((id) => [id, ...above(id)]))];
}

/** Why the server refuses this value, or nothing. */
function problemOf(
  archive: Archive,
  { field, value }: Document['custom_fields'][number],
): string | undefined {
  const type = archive.customFields.find(({ id }) => id === field)?.data_type;
  if (type === 'string' && typeof value === 'string' && value.length > 128)
    return 'Use at most 128 characters.';
  if (type === 'url' && typeof value === 'string' && !/^[a-z][a-z\d+.-]*:./i.test(value))
    return 'This is no address.';
  return undefined;
}

type Refused = Record<string, unknown>;

/** Changes the document, or says why not, in the form of the API. */
export function changeDocument(archive: Archive, document: Document, body: Change): Refused | undefined {
  const accepted = Object.fromEntries(Object.entries(body).filter(([key]) => changeable.includes(key)));
  const refused: Refused = {};
  const { title, archive_serial_number: serial, custom_fields: values } = body;
  if (typeof title === 'string' && title.length > 128) refused.title = ['Use at most 128 characters.'];
  const holder = archive.documents.find(
    (other) => other.id !== document.id && serial != null && other.archive_serial_number === serial,
  );
  if (holder) refused.archive_serial_number = [`Document ${holder.id} has this number already.`];
  const wrong = (values ?? []).flatMap((value, place): [number, object][] => {
    if (!archive.customFields.some(({ id }) => id === value.field))
      return [[place, { field: [`There is no custom field with the ID ${value.field}.`] }]];
    const problem = problemOf(archive, value);
    return problem ? [[place, { non_field_errors: [problem] }]] : [];
  });
  if (wrong.length) refused.custom_fields = Object.fromEntries(wrong);
  if (Object.keys(refused).length) return refused;

  const inbox = archive.tags.filter((tag) => tag.is_inbox_tag).map(({ id }) => id);
  const unwanted = [...(body.remove_tags ?? []), ...(body.remove_inbox_tags ? inbox : [])];
  const { view, change } = body.set_permissions ?? {};
  const before = document.permissions ?? nobody;
  Object.assign(document, accepted, {
    tags: tagsAfter(archive.tags, document.tags, body.tags ?? document.tags, unwanted),
    permissions: { view: { ...before.view, ...view }, change: { ...before.change, ...change } },
    // Two changes in one millisecond are two changes.
    modified: new Date(Math.max(Date.now(), Date.parse(document.modified) + 1)).toISOString(),
  });
  return undefined;
}

export const nobody = { view: { users: [], groups: [] }, change: { users: [], groups: [] } };

/** The parts of a document or a label that say who may use it. */
interface Owned {
  owner: number | null;
  permissions?: Document['permissions'];
}

/** What this user may do, as the parameter `user_access` asks for it. `rights` is missing for an administrator. */
export function accessOf(
  { owner, permissions = nobody }: Owned,
  user: number,
  rights: string[] | undefined,
  kind = 'document',
) {
  if (!rights) return { view: true, change: true, delete: true, share: true };
  const isOwn = owner === null || owner === user;
  const holds = (way: 'view' | 'change') => permissions[way]?.users?.includes(user) === true;
  const change = rights.includes(`change_${kind}`) && (isOwn || holds('change'));
  return {
    view: rights.includes(`view_${kind}`) && (isOwn || holds('view') || holds('change')),
    change,
    delete: rights.includes(`delete_${kind}`) && isOwn,
    share: change && isOwn,
  };
}

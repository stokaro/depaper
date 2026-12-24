/**
 * Answers the API requests of the interface from the synthetic archive. It is
 * used by `pnpm dev`, `pnpm preview` and the browser tests, until the server
 * has these endpoints. It is not part of the built interface.
 */

import type { IncomingHttpHeaders } from 'node:http';
import { type Archive, createArchive } from './archive.ts';
import { accessOf, changeDocument, type Document, nobody } from './changes.ts';
import { fileAnswer, sampleDocument } from './files.ts';
import { createImports } from './imports.ts';
import { filtered, selectionData, sorted, withHit } from './list.ts';
import type { Listen } from './live.ts';

const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const missing = (): Response => json({ detail: 'No such object.' }, 404);

function listAnswer(results: unknown[], url: URL, more: object = {}): Response {
  const size = Number(url.searchParams.get('page_size')) || 25;
  const page = Number(url.searchParams.get('page')) || 1;
  const start = (page - 1) * size;
  if (page > 1 && start >= results.length) return missing();
  const link = (target: number): string => {
    const address = new URL(url);
    address.searchParams.set('page', String(target));
    return address.href;
  };
  return json({
    count: results.length,
    next: start + size < results.length ? link(page + 1) : null,
    previous: page > 1 ? link(page - 1) : null,
    results: results.slice(start, start + size),
    ...more,
  });
}

/** The answer to a change, or the reasons against it. */
function change(archive: Archive, document: Document, body: object, url: URL): Response | undefined {
  const since = url.searchParams.get('unchanged_since');
  if (since && since !== document.modified)
    return json({ detail: 'Somebody has changed this document in the meantime.' }, 409);
  const refused = changeDocument(archive, document, body);
  return refused && json(refused, 400);
}

type Label = Archive['tags'][number];
type CustomField = Archive['customFields'][number];

function create(labels: Label[], { name, color }: { name: string; color?: string }): Response {
  if (labels.some((label) => label.name === name))
    return json({ name: ['You have an object with this name already.'] }, 400);
  const [example] = labels;
  const id = Math.max(...labels.map((label) => label.id)) + 1;
  const own = { id, name, document_count: 0, parent: null, children: [] };
  const label = { ...example, ...own, ...(color && { color }) } as Label;
  labels.push(label);
  return json(label, 201);
}

function createField(
  archive: Archive,
  field: Pick<CustomField, 'name' | 'data_type' | 'extra_data'>,
): Response {
  if (archive.customFields.some(({ name }) => name === field.name))
    return json({ name: ['There is a custom field with this name already.'] }, 400);
  const id = Math.max(...archive.customFields.map((one) => one.id)) + 1;
  const options = field.extra_data?.select_options?.map(({ label }, index) => ({
    id: `${id}-${index}`,
    label,
  }));
  const extra_data = { ...field.extra_data, ...(options && { select_options: options }) };
  const created = { ...field, id, extra_data } as CustomField;
  archive.customFields.push(created);
  return json(created, 201);
}

/** Everything that an administrator may do. A test that needs less replaces the answer. */
const permissions = [
  'document',
  'tag',
  'correspondent',
  'documenttype',
  'storagepath',
  'customfield',
  'savedview',
  'sharelink',
  'sharelinkbundle',
  'workflow',
  'ocrtemplate',
  'mailaccount',
  'mailrule',
  'user',
  'group',
  'note',
  'paperlesstask',
  'uisettings',
  'applicationconfiguration',
].flatMap((kind) => ['view', 'add', 'change', 'delete'].map((action) => `${action}_${kind}`));

const user = {
  id: 1,
  username: 'anna',
  first_name: 'Anna',
  last_name: 'Example',
  is_staff: true,
  is_superuser: true,
};

/** The headers of a request that this API looks at. */
export const sentHeaders = ({
  cookie = '',
  'content-type': type,
  'idempotency-key': key,
  range,
}: IncomingHttpHeaders) => ({
  Cookie: cookie,
  ...(typeof key === 'string' && { 'Idempotency-Key': key }),
  ...(type && { 'Content-Type': type }),
  ...(range && { Range: range }),
});

/** Tests that upload files or store preferences are other users, so that they do not disturb each other. */
const userWith = (cookies: string) => Number(/\btest_user=(\d+)/.exec(cookies)?.[1] ?? user.id);
const userOf = (request: Request) => userWith(request.headers.get('Cookie') ?? '');

/** A test with fewer rights writes them down in a cookie: the number of the user, and then the rights. */
function rightsOf(request: Request): { id: number; rights: string[] | undefined } {
  const [, id, rights] = /\btest_rights=(\d+)\.([\w.]*)/.exec(request.headers.get('Cookie') ?? '') ?? [];
  return { id: Number(id ?? user.id), rights: rights?.split('.') };
}

export function createApi(archive = createArchive()): {
  answer: (request: Request) => Promise<Response>;
  listen: Listen;
} {
  /** The preferences of each user. */
  const stored = new Map<number, Record<string, unknown>>();
  const imports = createImports();
  const listen: Listen = (cookies, send) => imports.listen(userWith(cookies), send);
  const answer = async (request: Request): Promise<Response> => {
    const url = new URL(request.url);
    const [, , resource, id, action] = url.pathname.split('/');
    const labels = {
      correspondents: archive.correspondents,
      document_types: archive.documentTypes,
      storage_paths: archive.storagePaths,
      tags: archive.tags,
    }[resource ?? ''] as Label[] | undefined;
    if (labels)
      return request.method === 'POST' ? create(labels, await request.json()) : listAnswer(labels, url);
    if (resource === 'users') return listAnswer(archive.users, url);
    if (resource === 'groups') return listAnswer(archive.groups, url);
    if (resource === 'custom_fields') {
      if (request.method === 'POST') return createField(archive, await request.json());
      const { compare } = new Intl.Collator('en');
      return listAnswer(
        archive.customFields.toSorted((one, other) => compare(one.name, other.name)),
        url,
      );
    }
    if (resource === 'ui_settings') {
      const id = userOf(request);
      if (request.method === 'POST') {
        const { settings } = (await request.json()) as { settings: Record<string, unknown> };
        stored.set(id, settings);
        return json({ success: true });
      }
      return json({ user: { ...user, id }, settings: stored.get(id) ?? {}, permissions });
    }
    if (resource === 'tasks') return listAnswer(imports.tasks(url.searchParams), url);
    if (resource !== 'documents') return missing();
    if (id === 'post_document') {
      const key = request.headers.get('Idempotency-Key');
      return imports.receive(await request.formData(), userOf(request), key);
    }
    if (id === 'next_asn') {
      const numbers = archive.documents.map((document) => document.archive_serial_number ?? 0);
      return json(numbers.reduce((highest, number) => Math.max(highest, number), 0) + 1);
    }
    if (!id) {
      const { searchParams: query } = url;
      const found = sorted(archive, filtered(archive, query), query.get('ordering') || '-created');
      // The start of the text is enough for a card.
      const cut = found.map((document) =>
        withHit(
          document.content.length > 550 ? { ...document, content: document.content.slice(0, 550) } : document,
          query,
        ),
      );
      const isWanted = query.get('include_selection_data') === 'true';
      return listAnswer(cut, url, isWanted ? { selection_data: selectionData(archive, found) } : {});
    }

    const document =
      archive.documents.find((candidate) => String(candidate.id) === id) ??
      imports.document(Number(id)) ??
      sampleDocument(Number(id));
    if (!document) return missing();
    if (action === 'root') return json({ root_id: document.id });
    const sender = archive.correspondents.find(({ id: key }) => key === document.correspondent)?.name ?? '';
    const file = fileAnswer(document, sender, action, request);
    if (file) return file;
    if (request.method === 'DELETE') {
      archive.documents.splice(archive.documents.indexOf(document), 1);
      return new Response(null, { status: 204 });
    }
    if (request.method === 'PATCH') {
      const refusal = change(archive, document, await request.json(), url);
      if (refusal) return refusal;
    }
    const { permissions: shared = nobody, ...answered } = document;
    const asks = (name: string) => url.searchParams.get(name) === 'true';
    const { id: reader, rights } = rightsOf(request);
    return json({
      ...answered,
      ...(asks('full_perms') && { permissions: shared }),
      ...(asks('user_access') && { user_access: accessOf(document, reader, rights) }),
    });
  };
  return { answer, listen };
}

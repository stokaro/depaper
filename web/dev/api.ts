/**
 * Answers the API requests of the interface from the synthetic archive. It is
 * used by `pnpm dev`, `pnpm preview` and the browser tests, until the server
 * has these endpoints. It is not part of the built interface.
 */

import type { IncomingHttpHeaders } from 'node:http';
import type { components } from '../src/api/schema.ts';
import { type Archive, createArchive } from './archive.ts';
import { createImports } from './imports.ts';
import { createPdf } from './pdf.ts';

type Document = components['schemas']['Document'];

const changeable = ['title', 'created', 'correspondent', 'document_type', 'tags', 'archive_serial_number'];

const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const missing = (): Response => json({ detail: 'No such object.' }, 404);

function listAnswer(results: unknown[], url: URL): Response {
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
  });
}

function sorted(archive: Archive, ordering: string): Document[] {
  const descending = ordering.startsWith('-');
  const field = ordering.replace(/^-/, '');
  const names = (list: { id: number; name: string }[]) => new Map(list.map(({ id, name }) => [id, name]));
  const correspondents = names(archive.correspondents);
  const types = names(archive.documentTypes);
  const value = (document: Document): string | number | undefined => {
    if (field === 'correspondent__name') return correspondents.get(document.correspondent ?? 0);
    if (field === 'document_type__name') return types.get(document.document_type ?? 0);
    return (document as Record<string, unknown>)[field] as string | number | undefined;
  };
  const compare = new Intl.Collator('en').compare;
  return archive.documents
    .map((document) => ({ document, key: value(document) ?? null }))
    .sort((left, right) => {
      if (left.key === null || right.key === null)
        return Number(left.key === null) - Number(right.key === null);
      const order =
        typeof left.key === 'number' ? left.key - Number(right.key) : compare(left.key, String(right.key));
      return (descending ? -order : order) || right.document.id - left.document.id;
    })
    .map(({ document }) => document);
}

function change(archive: Archive, document: Document, body: Record<string, unknown>): Response {
  const accepted = Object.fromEntries(Object.entries(body).filter(([key]) => changeable.includes(key)));
  const refused: Record<string, string[]> = {};
  const { title, archive_serial_number: serial } = accepted;
  if (typeof title === 'string' && title.length > 128) refused.title = ['Use at most 128 characters.'];
  const owner = archive.documents.find(
    (other) => other.id !== document.id && serial != null && other.archive_serial_number === serial,
  );
  if (owner) refused.archive_serial_number = [`Document ${owner.id} has this number already.`];
  if (Object.keys(refused).length) return json(refused, 400);
  Object.assign(document, accepted);
  return json(document);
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
}: IncomingHttpHeaders) => ({
  Cookie: cookie,
  ...(typeof key === 'string' && { 'Idempotency-Key': key }),
  ...(type && { 'Content-Type': type }),
});

/** Tests that upload files or store preferences are other users, so that they do not disturb each other. */
const userOf = (request: Request) =>
  Number(/\btest_user=(\d+)/.exec(request.headers.get('Cookie') ?? '')?.[1] ?? user.id);

export function createApi(archive = createArchive()): (request: Request) => Promise<Response> {
  /** The preferences of each user. */
  const stored = new Map<number, Record<string, unknown>>();
  const imports = createImports();
  return async (request) => {
    const url = new URL(request.url);
    const [, , resource, id, action] = url.pathname.split('/');
    if (resource === 'correspondents') return listAnswer(archive.correspondents, url);
    if (resource === 'document_types') return listAnswer(archive.documentTypes, url);
    if (resource === 'tags') return listAnswer(archive.tags, url);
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
    if (!id) {
      const serial = url.searchParams.get('archive_serial_number');
      const tags = (url.searchParams.get('tags__id__all') ?? '').split(',').filter(Boolean).map(Number);
      const found = sorted(archive, url.searchParams.get('ordering') ?? '-created').filter(
        (document) =>
          (serial === null || String(document.archive_serial_number) === serial) &&
          tags.every((tag) => document.tags.includes(tag)),
      );
      return listAnswer(found, url);
    }

    const document =
      archive.documents.find((candidate) => String(candidate.id) === id) ?? imports.document(Number(id));
    if (!document) return missing();
    if (action === 'root') return json({ root_id: document.id });
    if (action === 'preview') {
      const sender = archive.correspondents.find(({ id: key }) => key === document.correspondent)?.name ?? '';
      const file = createPdf(document.title || `Document ${id}`, sender, document.page_count ?? 1);
      return new Response(file as BodyInit, { headers: { 'Content-Type': 'application/pdf' } });
    }
    if (request.method === 'PATCH') return change(archive, document, await request.json());
    return json(document);
  };
}

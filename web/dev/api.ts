/**
 * Answers the API requests of the interface from the synthetic archive. It is
 * used by `pnpm dev`, `pnpm preview` and the browser tests, until the server
 * has these endpoints. It is not part of the built interface.
 */

import type { IncomingHttpHeaders } from 'node:http';
import type { components } from '../src/api/schema.ts';
import { type Archive, createArchive } from './archive.ts';
import { createImports } from './imports.ts';
import { filtered, selectionData, sorted } from './list.ts';
import { createPdf } from './pdf.ts';

type Document = components['schemas']['Document'];

const changeable = [
  'title',
  'created',
  'correspondent',
  'document_type',
  'storage_path',
  'tags',
  'archive_serial_number',
  'content',
  'owner',
];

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
  Object.assign(document, accepted, { modified: new Date().toISOString() });
  if (body.remove_inbox_tags) {
    const inbox = archive.tags.filter((tag) => tag.is_inbox_tag).map(({ id }) => id);
    document.tags = document.tags.filter((id) => !inbox.includes(id));
  }
  return json(document);
}

type Label = Archive['tags'][number];

function create(labels: Label[], { name }: { name: string }): Response {
  if (labels.some((label) => label.name === name))
    return json({ name: ['You have an object with this name already.'] }, 400);
  const [example] = labels;
  const id = Math.max(...labels.map((label) => label.id)) + 1;
  const label = { ...example, id, name, document_count: 0, parent: null, children: [] } as Label;
  labels.push(label);
  return json(label, 201);
}

/** A page with lines of different length, so that two documents look different. */
function thumbnail({ id }: Document): Response {
  const line = (index: number) => {
    const width = index === 0 ? 70 + ((id * 7) % 60) : 60 + ((id * (index + 3) * 13) % 110);
    return `<rect x="22" y="${28 + index * 14 + (index ? 14 : 0)}" width="${width}" height="${index ? 5 : 9}"/>`;
  };
  const lines = Array.from({ length: 5 + (id % 9) }, (_, index) => line(index)).join('');
  const picture = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 210 297"><path fill="#fff" d="M0 0h210v297H0z"/><g fill="#454b50">${lines}</g></svg>`;
  return new Response(picture, { headers: { 'Content-Type': 'image/svg+xml' } });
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
    const labels = {
      correspondents: archive.correspondents,
      document_types: archive.documentTypes,
      storage_paths: archive.storagePaths,
      tags: archive.tags,
    }[resource ?? ''] as Label[] | undefined;
    if (labels)
      return request.method === 'POST' ? create(labels, await request.json()) : listAnswer(labels, url);
    if (resource === 'users') return listAnswer(archive.users, url);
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
      const { searchParams: query } = url;
      const found = sorted(archive, filtered(archive, query), query.get('ordering') || '-created');
      // The start of the text is enough for a card.
      const cut = found.map((document) =>
        document.content.length > 550 ? { ...document, content: document.content.slice(0, 550) } : document,
      );
      const isWanted = query.get('include_selection_data') === 'true';
      return listAnswer(cut, url, isWanted ? { selection_data: selectionData(archive, found) } : {});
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
    if (action === 'thumb') return thumbnail(document);
    if (request.method === 'DELETE') {
      archive.documents.splice(archive.documents.indexOf(document), 1);
      return new Response(null, { status: 204 });
    }
    if (request.method === 'PATCH') return change(archive, document, await request.json());
    return json(document);
  };
}

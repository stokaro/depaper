/**
 * Answers the API requests of the interface from the synthetic archive. It is
 * used by `pnpm dev`, `pnpm preview` and the browser tests, until the server
 * has these endpoints. It is not part of the built interface.
 */

import type { IncomingHttpHeaders } from 'node:http';
import type { components } from '../src/api/schema.ts';
import { type Archive, createArchive } from './archive.ts';
import { fileAnswer, sampleDocument } from './files.ts';
import { createImports } from './imports.ts';
import { filtered, selectionData, sorted, withHit } from './list.ts';
import type { Listen } from './live.ts';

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
    if (request.method === 'PATCH') return change(archive, document, await request.json());
    return json(document);
  };
  return { answer, listen };
}

/**
 * Answers the API requests of the interface from the synthetic archive. It is
 * used by `pnpm dev`, `pnpm preview` and the browser tests, until the server
 * has these endpoints. It is not part of the built interface.
 */

import type { components } from '../src/api/schema.ts';
import { type Archive, createArchive } from './archive.ts';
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

export function createApi(archive = createArchive()): (request: Request) => Promise<Response> {
  return async (request) => {
    const url = new URL(request.url);
    const [, , resource, id, action] = url.pathname.split('/');
    if (resource === 'correspondents') return listAnswer(archive.correspondents, url);
    if (resource === 'document_types') return listAnswer(archive.documentTypes, url);
    if (resource === 'tags') return listAnswer(archive.tags, url);
    if (resource === 'ui_settings') {
      const user = { id: 1, username: 'anna' };
      return json({ user, settings: {}, permissions: ['view_document', 'change_document'] });
    }
    if (resource !== 'documents') return missing();
    if (!id) return listAnswer(sorted(archive, url.searchParams.get('ordering') ?? '-created'), url);

    const document = archive.documents.find((candidate) => String(candidate.id) === id);
    if (!document) return missing();
    if (action === 'preview') {
      const sender = archive.correspondents.find(({ id: key }) => key === document.correspondent)?.name ?? '';
      const file = createPdf(document.title || `Document ${id}`, sender, document.page_count ?? 1);
      return new Response(file as BodyInit, { headers: { 'Content-Type': 'application/pdf' } });
    }
    if (request.method === 'PATCH') return change(archive, document, await request.json());
    return json(document);
  };
}

/** The links of the synthetic archive for people without an account. */

import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';
import { accessOf, type Document } from './changes.ts';

type Schemas = components['schemas'];
type Link = Schemas['ShareLink'];
type Bundle = Schemas['ShareLinkBundle'];
type LinkInput = Pick<Link, 'document'> & Partial<Pick<Link, 'expiration' | 'file_version'>>;

interface Reader {
  id: number;
  /** Missing for an administrator. */
  rights: string[] | undefined;
}

/** Milliseconds until the server begins to pack, and until the ZIP file is ready. */
const times = { begin: 1000, end: 3000 };
/** The server packs as long as a document has this title, so that a test can look at it. */
const large = 'A large file';
/** The file of a document with this title is not there. */
const withoutFile = 'Without a file';
const day = 24 * 60 * 60 * 1000;

const json = (body: unknown, status = 200) => Response.json(body, { status });
const missing = () => json({ detail: 'Not found.' }, 404);
const forbidden = () => json({ detail: 'Your rights do not allow this.' }, 403);
const has = ({ rights }: Reader, right: string) => !rights || rights.includes(right);

/** Sorts by one field, and the newest entries are the first ones without an order. An empty value comes last. */
function sorted<Item extends { id: number }>(entries: Item[], ordering: string | null): Item[] {
  const key = (ordering || '-id').replace(/^-/, '');
  const field = (key === 'document__title' ? 'document_title' : key) as keyof Item;
  const way = ordering && !ordering.startsWith('-') ? 1 : -1;
  const [first, second] = [(one: Item) => String(one[field] ?? '~'), (one: Item) => one.id];
  return entries.toSorted((one, other) => {
    const order = field === 'id' ? 0 : first(one).localeCompare(first(other));
    return way * (order || second(one) - second(other));
  });
}

export function createShares(archive: Archive) {
  const links: { link: Link; creator: Reader }[] = [];
  const bundles: { bundle: Bundle; creator: Reader; begun: number }[] = [];
  let last = 0;
  const next = () => {
    last += 1;
    return { id: last, slug: `Link${String(last).padStart(46, '0')}`, created: new Date().toISOString() };
  };
  const byId = (id: number) =>
    archive.documents.find(
      (document) => document.id === id || document.versions.some((version) => version.id === id),
    );

  const shown = ({ link, creator }: (typeof links)[number], reader: Reader): Link => {
    const document = byId(link.document);
    const isOver = link.expiration !== null && Date.parse(link.expiration) <= Date.now();
    const opens = document && accessOf(document, creator.id, creator.rights).view;
    const username = archive.users.find(({ id }) => id === creator.id)?.username ?? 'anna';
    const isOwn = creator.id === reader.id;
    return {
      ...link,
      document_title: document?.title ?? '',
      link_details: {
        state: isOver ? 'expired' : opens ? 'works' : 'creator_without_right',
        creator: isOwn || has(reader, 'view_user') ? { id: creator.id, username } : null,
        can_be_deleted:
          has(reader, 'delete_sharelink') &&
          (isOwn || (!!document && accessOf(document, reader.id, reader.rights).change)),
      },
    };
  };

  const withDetails = (bundle: Bundle, creator: Reader, reader: Reader): Bundle => {
    const isOver = bundle.expiration !== null && Date.parse(bundle.expiration) <= Date.now();
    const username = archive.users.find(({ id }) => id === creator.id)?.username ?? 'anna';
    const { status } = bundle;
    const state = status === 'ready' ? 'works' : status === 'failed' ? 'failed' : 'waiting';
    return {
      ...bundle,
      bundle_details: {
        state: isOver ? 'expired' : state,
        creator: { id: creator.id, username },
        can_be_deleted: has(reader, 'delete_sharelinkbundle'),
      },
    };
  };

  /** What the state is now. The work goes on without any requests, as on the server. */
  const present = (one: (typeof bundles)[number]): Bundle => {
    const { bundle } = one;
    if (bundle.documents.some((id) => byId(id)?.title === large)) one.begun = Date.now() - times.begin;
    const { begun } = one;
    const spent = Date.now() - begun;
    if (spent < times.end) return { ...bundle, status: spent < times.begin ? 'pending' : 'processing' };
    if (bundle.documents.some((id) => byId(id)?.title === withoutFile)) {
      const error = { bundle_id: bundle.id, message: 'The file is not there.', timestamp: null };
      return { ...bundle, status: 'failed', last_error: { ...error, exception_type: 'FileMissing' } };
    }
    const size_bytes = bundle.documents.length * 1_250_000;
    return { ...bundle, status: 'ready', size_bytes, built_at: new Date(begun + times.end).toISOString() };
  };

  return {
    /** The links to one document, for those who may change it. */
    ofDocument(document: Document, reader: Reader): Response {
      if (
        !has(reader, 'view_sharelink') ||
        !accessOf(document, reader.id, reader.rights && ['change_document']).change
      )
        return forbidden();
      const found = links.filter(({ link }) => byId(link.document)?.id === document.id);
      const now = Date.now();
      const working = found.filter(({ link: { expiration } }) => !expiration || Date.parse(expiration) > now);
      return json(working.map((one) => shown(one, reader)).reverse());
    },

    async create(request: Request, reader: Reader, pinned?: number) {
      if (!has(reader, 'add_sharelink')) return forbidden();
      const {
        document: sent,
        expiration = null,
        file_version = 'archive',
      } = (await request.json()) as LinkInput;
      const document = pinned ?? sent;
      const root = byId(document);
      // The tests also seed older links whose creator has lost access since then.
      if (pinned !== undefined && (!root || !accessOf(root, reader.id, reader.rights).view)) return missing();
      const link = {
        ...next(),
        document,
        document_title: root?.title ?? '',
        expiration,
        file_version,
        ...(pinned !== undefined && { pinned_version: pinned }),
      };
      links.push({ link, creator: reader });
      return json(link, 201);
    },

    async links(id: string | undefined, request: Request, reader: Reader) {
      if (request.method === 'POST') return this.create(request, reader);
      if (!has(reader, 'view_sharelink')) return forbidden();
      if (!id) {
        const own = links.filter(({ creator }) => !reader.rights || creator.id === reader.id);
        const { searchParams: query } = new URL(request.url);
        return sorted(
          own.map((one) => shown(one, reader)),
          query.get('ordering'),
        );
      }
      const place = links.findIndex(({ link }) => String(link.id) === id);
      const { [place]: found } = links;
      if (!found) return missing();
      if (request.method !== 'DELETE') return json(shown(found, reader));
      if (!shown(found, reader).link_details?.can_be_deleted) return forbidden();
      links.splice(place, 1);
      return new Response(null, { status: 204 });
    },

    async bundles(id: string | undefined, action: string | undefined, request: Request, reader: Reader) {
      if (request.method === 'POST' && !id) {
        if (!has(reader, 'add_sharelinkbundle')) return forbidden();
        const body = (await request.json()) as Schemas['ShareLinkBundleCreateRequest'];
        const { document_ids: documents, expiration_days: days, file_version = 'archive' } = body;
        const begun = Date.now();
        const bundle: Bundle = {
          ...next(),
          expiration: days ? new Date(begun + days * day).toISOString() : null,
          file_version,
          status: 'pending',
          size_bytes: null,
          built_at: null,
          last_error: null,
          documents,
          document_count: documents.length,
        };
        bundles.push({ bundle, creator: reader, begun });
        return json(bundle, 201);
      }
      if (!id) {
        if (!has(reader, 'view_sharelinkbundle')) return forbidden();
        const own = bundles.filter(({ creator }) => !reader.rights || creator.id === reader.id);
        const { searchParams: query } = new URL(request.url);
        return sorted(
          own.map((one) => withDetails(present(one), one.creator, reader)),
          query.get('ordering'),
        );
      }
      if (request.method === 'GET' && !has(reader, 'view_sharelinkbundle')) return forbidden();
      const place = bundles.findIndex(
        ({ bundle, creator }) => String(bundle.id) === id && (!reader.rights || creator.id === reader.id),
      );
      const { [place]: found } = bundles;
      if (!found) return missing();
      if (request.method === 'DELETE') {
        if (!has(reader, 'delete_sharelinkbundle')) return forbidden();
        bundles.splice(place, 1);
        return new Response(null, { status: 204 });
      }
      if (action === 'rebuild') found.begun = Date.now();
      return json(present(found));
    },
  };
}

import { keepPreviousData, queryOptions } from '@tanstack/react-query';
import { pageAddress } from '../address.ts';
import { allPages } from '../api/all-pages.ts';
import { api, body, type Document, type Myself, RequestError } from '../api/client.ts';
import type { components } from '../api/schema.ts';

type Schemas = components['schemas'];
export type ShareLink = Schemas['ShareLink'];
export type Bundle = Schemas['ShareLinkBundle'];
export type LinkDetails = Schemas['ShareLinkDetails'];

/** The days after which a new link ends. Without a number, it never does. */
export const periods = ['1', '7', '30', 'never'] as const;
export type Period = (typeof periods)[number];
export const daysOf = (period: Period): number | null => (period === 'never' ? null : Number(period));

const day = 24 * 60 * 60 * 1000;

/** The days that are left, or 0 for a link that has ended. */
export const daysLeft = (expiration: string, now: number): number =>
  Math.max(0, Math.ceil((Date.parse(expiration) - now) / day));

/**
 * The address for somebody without an account. The browser can know the server under another name than the rest of
 * the world, so the setting of the server comes first.
 */
export function shareAddress(slug: string, { settings }: Pick<Myself, 'settings'>): string {
  const { public_address: known } = settings as { public_address?: string | null };
  const server = known || `${location.origin}${pageAddress('')}`;
  return `${server.replace(/\/$/, '')}/share/${slug}`;
}

const withDetails = { link_details: true };

/** The links to a document. Whoever may change it sees the links of all users, and everybody else the own ones. */
export const linksQuery = ({ id, versions }: Pick<Document, 'id' | 'versions'>, seesAll: boolean) =>
  queryOptions({
    queryKey: ['share-links', id, seesAll],
    queryFn: async (): Promise<ShareLink[]> => {
      if (seesAll) {
        const params = { path: { id }, query: withDetails };
        return body(await api.GET('/api/documents/{id}/share_links/', { params }));
      }
      const own = await allPages(async (page) => {
        const query = { ...page, ...withDetails, ordering: '-created' };
        return body(await api.GET('/api/share_links/', { params: { query } }));
      });
      const files = new Set([id, ...versions.map((version) => version.id)]);
      return own.filter(({ document }) => files.has(document));
    },
    // Each opening shows the present state.
    staleTime: 0,
    gcTime: 0,
  });

/** The part of a list that the page shows. */
export interface ListPart {
  page: number;
  size: 25 | 50 | 100;
  ordering: string;
}

/** The server packs a file or somebody else deletes a link. The lists show it soon, as the tasks do. */
const news = 5000;

const listOptions = <Item>(
  list: string,
  part: ListPart,
  load: (query: { page: string; page_size: number; ordering: string }) => Promise<{
    count: number;
    results: Item[];
  }>,
) =>
  queryOptions({
    queryKey: ['share-lists', list, part],
    queryFn: () => load({ page: String(part.page), page_size: part.size, ordering: part.ordering }),
    placeholderData: keepPreviousData,
    refetchInterval: news,
    staleTime: 0,
  });

/** All links to one document that the user can see. */
export const linksPageQuery = (part: ListPart) =>
  listOptions('links', part, async (query) => {
    const params = { query: { ...query, ...withDetails } };
    return body(await api.GET('/api/share_links/', { params }));
  });

export const bundlesPageQuery = (part: ListPart) =>
  listOptions('bundles', part, async (query) => {
    const params = { query: { ...query, bundle_details: true } };
    return body(await api.GET('/api/share_link_bundles/', { params }));
  });

export type LinksPageQuery<Item> = (part: ListPart) => ReturnType<typeof listOptions<Item>>;

const fileVersion = (isArchive: boolean): 'archive' | 'original' => (isArchive ? 'archive' : 'original');

export async function createLink(file: number, isArchive: boolean, days: number | null): Promise<ShareLink> {
  const expiration = days === null ? null : new Date(Date.now() + days * day).toISOString();
  const link = { file_version: fileVersion(isArchive), expiration };
  // The ID of a document can also mean its first file. Never fall back to a
  // document link when the request to share one particular file fails.
  const params = { path: { id: file } };
  return body(await api.POST('/api/documents/{id}/share_links/create/', { params, body: link }));
}

export async function createBundle(
  files: readonly number[],
  isArchive: boolean,
  days: number | null,
): Promise<Bundle> {
  const bundle = {
    document_ids: [...files],
    file_version: fileVersion(isArchive),
    expiration_days: days,
  };
  return body(await api.POST('/api/share_link_bundles/', { body: bundle }));
}

/** How long the page waits before it asks again whether the ZIP file is ready. */
const pause = 2000;

export const isInWork = ({ status }: Bundle): boolean => status === 'pending' || status === 'processing';

export const getBundle = async (id: number): Promise<Bundle> =>
  body(await api.GET('/api/share_link_bundles/{id}/', { params: { path: { id } } }));

export const bundleQuery = (created: Bundle | undefined) =>
  queryOptions({
    queryKey: ['share-bundle', created?.id],
    queryFn: () => getBundle(created?.id ?? 0),
    enabled: created !== undefined,
    refetchInterval: ({ state }) => (!state.data || isInWork(state.data) ? pause : false),
    gcTime: 0,
  });

export const packAgain = async (id: number): Promise<Bundle> =>
  body(await api.POST('/api/share_link_bundles/{id}/rebuild/', { params: { path: { id } } }));

// A 404 may mean the user lost access while the address still works.
export async function deleteLink(id: number): Promise<void> {
  body(await api.DELETE('/api/share_links/{id}/', { params: { path: { id } } }));
}

export async function deleteBundle(id: number): Promise<void> {
  body(await api.DELETE('/api/share_link_bundles/{id}/', { params: { path: { id } } }));
}

export const deletionUncertain = (error: unknown) =>
  error instanceof RequestError && (error.kind === 'missing' || error.kind === 'away');

/** Nobody may see the list any more. */
export const isForbidden = (error: unknown): boolean =>
  error instanceof RequestError && error.kind === 'forbidden';

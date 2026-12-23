import { keepPreviousData, queryOptions } from '@tanstack/react-query';
import { api, body, type Name } from './client.ts';

export type { Myself } from './client.ts';

/** Largest page that the API allows. Lists of names are loaded at once. */
const everything = 100_000;

function byId<Item extends Name>(page: { results: Item[] }): Map<number, Item> {
  return new Map(page.results.map((item) => [item.id, item]));
}

/** Who the user is, what the user may do and what the user has chosen. */
export const myselfQuery = queryOptions({
  queryKey: ['ui-settings'],
  queryFn: async ({ signal }) => body(await api.GET('/api/ui_settings/', { signal })),
  staleTime: Number.POSITIVE_INFINITY,
});

export const documentsQuery = (ordering: string, filters: Record<string, string> = {}) =>
  queryOptions({
    queryKey: ['documents', { ordering, filters }],
    queryFn: async ({ signal }) => {
      // #53 adds pages. Until then the list loads everything, which is the hardest case for the table.
      const page = body(
        await api.GET('/api/documents/', {
          params: { query: { ...filters, page_size: everything, ordering, truncate_content: true } },
          signal,
        }),
      );
      return { ...page, ordering };
    },
    placeholderData: keepPreviousData,
  });

export const documentQuery = (id: number) =>
  queryOptions({
    queryKey: ['document', id],
    queryFn: async ({ signal }) =>
      body(await api.GET('/api/documents/{id}/', { params: { path: { id } }, signal })),
    // The guard of the address loads the document, and the page must not ask again a moment later.
    staleTime: 5000,
    // Somebody else may have changed it while the user was in another window.
    refetchOnWindowFocus: 'always',
  });

const names = { staleTime: 60_000 };

export const correspondentsQuery = queryOptions({
  queryKey: ['correspondents'],
  queryFn: async () =>
    byId(body(await api.GET('/api/correspondents/', { params: { query: { page_size: everything } } }))),
  ...names,
});

export const documentTypesQuery = queryOptions({
  queryKey: ['document-types'],
  queryFn: async () =>
    byId(body(await api.GET('/api/document_types/', { params: { query: { page_size: everything } } }))),
  ...names,
});

export const tagsQuery = queryOptions({
  queryKey: ['tags'],
  queryFn: async () =>
    byId(body(await api.GET('/api/tags/', { params: { query: { page_size: everything } } }))),
  ...names,
});

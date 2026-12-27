import { keepPreviousData, queryOptions } from '@tanstack/react-query';
import { allPages, quickPage } from './all-pages.ts';
import { api, body, type Document, type Name } from './client.ts';
import { answerLimit } from './server-state.ts';
import { namesOfUsers } from './user-names.ts';

export type { Myself } from './client.ts';

/** Lists of names are loaded at once. */
const byId = async <Item extends Name>(
  ...[ask]: Parameters<typeof allPages<Item>>
): Promise<Map<number, Item>> => new Map((await allPages(ask)).map((item) => [item.id, item]));

/** Who the user is, what the user may do and what the user has chosen. */
export const myselfQuery = queryOptions({
  queryKey: ['ui-settings'],
  queryFn: async ({ signal }) => body(await api.GET('/api/ui_settings/', { signal })),
  staleTime: Number.POSITIVE_INFINITY,
});

/** One page of the document list. Without an order, the server decides. */
export interface ListQuestion {
  filters: Readonly<Record<string, string>>;
  ordering?: string | undefined;
  page: number;
  pageSize: number;
}

/** Everything that shows documents of a list begins with this key. */
const lists = 'documents';

export const documentsQuery = ({ filters, ordering, page, pageSize }: ListQuestion) =>
  queryOptions({
    queryKey: [lists, 'page', { filters, ordering, page, pageSize }],
    queryFn: async ({ signal }) => {
      const query = {
        ...filters,
        ...(ordering && { ordering }),
        page: String(page),
        page_size: pageSize,
        truncate_content: true,
        include_selection_data: true,
      };
      return body(await api.GET('/api/documents/', { params: { query }, signal }));
    },
    placeholderData: keepPreviousData,
  });

/** Everything about the documents on the dashboard begins with this key. */
export const dashboard = 'dashboard';

/** The numbers of the whole archive begin with this key. */
export const statistics = 'statistics';

export const statisticsQuery = queryOptions({
  queryKey: [statistics],
  queryFn: async ({ signal }) =>
    body(await api.GET('/api/statistics/', { signal: AbortSignal.any([signal, answerLimit()]) })),
  retry: false,
  // Their place says what is wrong. The rest of the page is complete without them.
  meta: { isUnnoticed: true },
});

/** Only the IDs of a page, and what shows a change. The page can be large, because the answer is small. */
export const listPartQuery = ({ filters, ordering, page, pageSize }: ListQuestion) =>
  queryOptions({
    queryKey: [lists, 'part', { filters, ordering, page, pageSize }],
    queryFn: async ({ signal }) => {
      const query = {
        ...filters,
        ...(ordering && { ordering }),
        page: String(page),
        page_size: pageSize,
        fields: 'id,modified',
      };
      const { count, results } = body(await api.GET('/api/documents/', { params: { query }, signal }));
      const known: { id: number; modified: string }[] = results;
      return { start: (page - 1) * pageSize, count, results: known };
    },
  });

/** An address with more IDs than this gets too long for some servers in front of Depaper. */
export const idsAtOnce = 300;
const mostParts = 5;

/** The IDs of all documents that match a filter, in the order of the list. With `among`, only of these. */
export async function matchingIds(
  filters: ListQuestion['filters'],
  among?: readonly number[],
  ordering?: string,
): Promise<number[]> {
  const ask = async (more?: { id__in: string }) => {
    const found = await allPages(async (page) => {
      const query = { ...filters, ...more, ...(ordering && { ordering }), ...page, fields: 'id' };
      // Without an answer, the selection would never be ready again.
      return body(await api.GET('/api/documents/', { params: { query }, signal: answerLimit() }));
    }, quickPage);
    return found.map(({ id }) => id);
  };
  if (!among) return ask();
  const isShort = among.length <= idsAtOnce * mostParts;
  // The filter can have a list of IDs itself. The order of the list needs one single answer.
  if ('id__in' in filters || !isShort || (ordering !== undefined && among.length > idsAtOnce)) {
    const wanted = new Set(among);
    return (await ask()).filter((id) => wanted.has(id));
  }
  const parts = Array.from({ length: Math.ceil(among.length / idsAtOnce) }, (_, index) =>
    among.slice(index * idsAtOnce, (index + 1) * idsAtOnce),
  );
  return (await Promise.all(parts.map((ids) => ask({ id__in: ids.join() })))).flat();
}

/** The number of documents and the one that was changed last. */
export interface ListState {
  count: number;
  id: number | undefined;
  modified: string | undefined;
}

export async function listState(
  filters: ListQuestion['filters'],
  signal: AbortSignal = answerLimit(),
): Promise<ListState> {
  const query = { ...filters, ordering: '-modified', page_size: 1, fields: 'id,modified' };
  const { count, results } = body(await api.GET('/api/documents/', { params: { query }, signal }));
  return { count, id: results[0]?.id, modified: results[0]?.modified };
}

/**
 * Changes when somebody adds, changes or removes a document of the list. It is
 * much less work for the server than the list itself, so the page can ask often.
 */
export const listStateQuery = (filters: ListQuestion['filters']) =>
  queryOptions({
    queryKey: ['documents-state', filters],
    queryFn: ({ signal }) => listState(filters, AbortSignal.any([signal, answerLimit()])),
    refetchInterval: 20_000,
    retry: false,
  });

/** The page of a document asks what the user may do with it, so that it offers nothing that the server refuses. */
export const withAccess = { user_access: true } as const;

/**
 * Whether the user still sees the document that is in the answer to a change. Whoever gives the own document
 * away sees it for the last time there. Without the right to see documents, the answer has only the ID.
 */
export const isStillSeen = (answer: Document | { id: number }): answer is Document =>
  'title' in answer && answer.user_access?.view !== false;

export const documentQuery = (id: number) =>
  queryOptions({
    queryKey: ['document', id],
    queryFn: async ({ client, queryKey, signal }) => {
      // The first answer may take its time. After that, the page asks again and again.
      const isRepeated = client.getQueryData(queryKey) !== undefined;
      const limited = isRepeated ? AbortSignal.any([signal, answerLimit()]) : signal;
      const params = { path: { id }, query: withAccess };
      return body(await api.GET('/api/documents/{id}/', { params, signal: limited }));
    },
    // The guard of the address loads the document, and the page must not ask again a moment later.
    staleTime: 5000,
    // Somebody else may have changed it while the user was in another window.
    refetchOnWindowFocus: 'always',
  });

/** Everything about tasks begins with this key. */
export const tasks = 'tasks';

/** How many tasks are in which state, without the ones that somebody has dismissed. */
export const taskCountsQuery = queryOptions({
  queryKey: [tasks, 'counts'],
  queryFn: async ({ signal }) => {
    const limited = AbortSignal.any([signal, answerLimit()]);
    const query = { acknowledged: false };
    return body(await api.GET('/api/tasks/status_counts/', { params: { query }, signal: limited }));
  },
  retry: false,
});

/** What the page of the trash shows of an entry. */
const trashFields = [
  'id',
  'title',
  'deleted_at',
  'root_document',
  'original_file_name',
  'mime_type',
  'archived_file_name',
  'versions',
  'user_access',
] as const satisfies (keyof Document)[];

/** A document in the trash, or a single version. Then `root_document` is its document. */
export type TrashEntry = Pick<Document, (typeof trashFields)[number]>;

/** Everything that shows the trash begins with this key. */
export const trash = 'trash';
export const trashPageSize = 25;

/** One page of the trash. What somebody has deleted last comes first, because people look for that. */
export const trashQuery = (page: number) =>
  queryOptions({
    queryKey: [trash, 'page', page],
    queryFn: async ({ client, queryKey, signal }) => {
      const isRepeated = client.getQueryData(queryKey) !== undefined;
      const limited = isRepeated ? AbortSignal.any([signal, answerLimit()]) : signal;
      const query = {
        ...withAccess,
        page: String(page),
        page_size: trashPageSize,
        ordering: '-deleted_at',
        fields: trashFields.join(),
      };
      const { count, results } = body(await api.GET('/api/trash/', { params: { query }, signal: limited }));
      const entries: TrashEntry[] = results;
      return { count, entries };
    },
    placeholderData: keepPreviousData,
    // No message tells that somebody has removed a document for good.
    refetchInterval: 20_000,
  });

/** Everything that is in the trash of this user now. */
export async function allInTrash(): Promise<Pick<TrashEntry, 'id' | 'root_document' | 'user_access'>[]> {
  const fields = 'id,root_document,user_access';
  return allPages(
    async (page) =>
      body(await api.GET('/api/trash/', { params: { query: { ...page, fields, ...withAccess } } })),
    quickPage,
  );
}

const names = { staleTime: 60_000 };

/** Loads all names of one kind. */
export const correspondentsQuery = queryOptions({
  queryKey: ['correspondents'],
  queryFn: async () =>
    byId(async (query) => body(await api.GET('/api/correspondents/', { params: { query } }))),
  ...names,
});

export const documentTypesQuery = queryOptions({
  queryKey: ['document-types'],
  queryFn: async () =>
    byId(async (query) => body(await api.GET('/api/document_types/', { params: { query } }))),
  ...names,
});

export const storagePathsQuery = queryOptions({
  queryKey: ['storage-paths'],
  queryFn: async () =>
    byId(async (query) => body(await api.GET('/api/storage_paths/', { params: { query } }))),
  ...names,
});

export const loadTags = (signal?: AbortSignal) =>
  byId(async (query) => body(await api.GET('/api/tags/', { params: { query }, ...(signal && { signal }) })));

export const tagsQuery = queryOptions({
  queryKey: ['tags'],
  queryFn: () => loadTags(),
  ...names,
});

/** The custom fields with their types, their options and their currency. */
export const loadCustomFields = (signal?: AbortSignal) =>
  byId(async (query) =>
    body(await api.GET('/api/custom_fields/', { params: { query }, ...(signal && { signal }) })),
  );

/** All saved views that the user can see, sorted by name. */
export const viewsQuery = queryOptions({
  queryKey: ['saved-views'],
  queryFn: async () =>
    byId(async (query) =>
      body(await api.GET('/api/saved_views/', { params: { query: { ...query, ...withAccess } } })),
    ),
  ...names,
});

export const customFieldsQuery = queryOptions({
  queryKey: ['custom-fields'],
  queryFn: () => loadCustomFields(),
  ...names,
});

export const groupsQuery = queryOptions({
  queryKey: ['groups'],
  queryFn: async () => byId(async (query) => body(await api.GET('/api/groups/', { params: { query } }))),
  ...names,
});

/** The titles of these documents. One that is missing in the answer is gone, or the user may not see it. */
export const titlesQuery = (ids: readonly number[]) =>
  queryOptions({
    queryKey: [lists, 'titles', [...ids].sort((one, other) => one - other)],
    queryFn: async ({ signal }) => {
      const parts = Array.from({ length: Math.ceil(ids.length / idsAtOnce) }, (_, index) =>
        ids.slice(index * idsAtOnce, (index + 1) * idsAtOnce),
      );
      const answers = parts.map(async (part) => {
        const query = { id__in: part.join(), page_size: part.length, fields: 'id,title' };
        return body(await api.GET('/api/documents/', { params: { query }, signal })).results;
      });
      return new Map((await Promise.all(answers)).flat().map(({ id, title }) => [id, title]));
    },
    enabled: ids.length > 0,
    placeholderData: keepPreviousData,
    ...names,
  });

/** A document with the same file as another one. */
export interface OlderCopy {
  id: number;
  isInTrash: boolean;
}

/** Which of these documents have a file that an older document has too, and the oldest one of these. */
export const olderCopiesQuery = (ids: readonly number[]) =>
  queryOptions({
    queryKey: [lists, 'older-copies', ids],
    queryFn: async ({ signal }) => {
      const query = { id__in: ids.join(), has_duplicates: true, page_size: ids.length, fields: 'id' };
      const { results } = body(await api.GET('/api/documents/', { params: { query }, signal }));
      const found = await Promise.all(
        results.map(async ({ id }): Promise<[number, OlderCopy][]> => {
          const params = { path: { id }, query: { fields: 'id,duplicate_documents' } };
          const { duplicate_documents: copies } = body(
            await api.GET('/api/documents/{id}/', { params, signal }),
          );
          // The numbers of the documents are in the order of the imports.
          const [oldest] = copies.filter((copy) => copy.id < id).sort((one, other) => one.id - other.id);
          return oldest ? [[id, { id: oldest.id, isInTrash: oldest.deleted_at !== null }]] : [];
        }),
      );
      return new Map(found.flat());
    },
    enabled: ids.length > 0,
    placeholderData: keepPreviousData,
    ...names,
  });

/** Documents with these words in the title. The answer is short, because the user reads it in a small list. */
export const titleSearchQuery = (words: string) =>
  queryOptions({
    queryKey: [lists, 'title-search', words],
    queryFn: async ({ signal }) => {
      const query = { title_search: words, page_size: 25, fields: 'id,title,user_can_change' };
      return body(await api.GET('/api/documents/', { params: { query }, signal }));
    },
    placeholderData: keepPreviousData,
  });

/** The users as owners of documents, with the name that others know them by. */
export const ownersQuery = queryOptions({
  queryKey: ['users'],
  queryFn: async () =>
    namesOfUsers(await allPages(async (query) => body(await api.GET('/api/users/', { params: { query } })))),
  ...names,
});

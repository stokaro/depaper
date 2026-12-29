import { type QueryClient, queryOptions } from '@tanstack/react-query';
import { allPages } from './all-pages.ts';
import { api, body, type Document, type Name } from './client.ts';
import { answerLimit } from './server-state.ts';

/** The questions that the start of the interface needs. All others are in queries.ts, and so is every new one. */

/** Lists of names are loaded at once. */
export const byId = async <Item extends Name>(
  ...[ask]: Parameters<typeof allPages<Item>>
): Promise<Map<number, Item>> => new Map((await allPages(ask)).map((item) => [item.id, item]));

/** Who the user is, what the user may do and what the user has chosen. */
export const myselfQuery = queryOptions({
  queryKey: ['ui-settings'],
  queryFn: async ({ signal }) => body(await api.GET('/api/ui_settings/', { signal })),
  staleTime: Number.POSITIVE_INFINITY,
});

/** Everything about the documents on the dashboard begins with this key. */
export const dashboard = 'dashboard';

/** The numbers of the whole archive begin with this key. */
export const statistics = 'statistics';

/** The page of a document asks what the user may do with it, so that it offers nothing that the server refuses. */
export const withAccess = { user_access: true } as const;

const latestKey = (id: number) => ['document', id];

/** Undoing a correction returns to the latest file. Do not revive stale text or access. */
export function rememberLatest(queries: QueryClient, answer: Document, version: number | undefined) {
  const queryKey = latestKey(answer.id);
  if (version === undefined || version === (answer.versions[0]?.id ?? answer.id)) {
    queries.setQueryData(queryKey, answer);
    return;
  }
  queries.removeQueries({ queryKey, type: 'inactive', exact: true });
  void queries.invalidateQueries({ queryKey, exact: true });
}

/** A version has its own text. Never put it in the cache entry for the latest file. */
export const documentQuery = (id: number, version?: number) =>
  queryOptions({
    queryKey: version === undefined ? latestKey(id) : [...latestKey(id), 'file', version],
    queryFn: async ({ client, queryKey, signal }) => {
      // The first answer may take its time. After that, the page asks again and again.
      const isRepeated = client.getQueryData(queryKey) !== undefined;
      const limited = isRepeated ? AbortSignal.any([signal, answerLimit()]) : signal;
      const params = { path: { id }, query: { ...withAccess, ...(version !== undefined && { version }) } };
      const answer = body(await api.GET('/api/documents/{id}/', { params, signal: limited }));
      if (version !== undefined && !limited.aborted) rememberLatest(client, answer, version);
      return answer;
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

/** Everything that shows the trash begins with this key. */
export const trash = 'trash';

/** How long the names of one kind count. */
export const names = { staleTime: 60_000 };

/** All saved views that the user can see, sorted by name. */
export const viewsQuery = queryOptions({
  queryKey: ['saved-views'],
  queryFn: async () =>
    byId(async (query) =>
      body(await api.GET('/api/saved_views/', { params: { query: { ...query, ...withAccess } } })),
    ),
  ...names,
});

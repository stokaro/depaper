import { keepPreviousData, type QueryClient, queryOptions } from '@tanstack/react-query';
import { api, body, RequestError } from '../api/client.ts';
import { correspondentsQuery, documentTypesQuery, tagsQuery, withAccess } from '../api/queries.ts';
import type { components } from '../api/schema.ts';
import type { Right } from '../pages/table.ts';
import { type LabelOrder, orderText } from './address.ts';

type Schemas = components['schemas'];

/** The names are the ones of the API. Storage paths follow with #98. */
export type LabelKind = 'tags' | 'correspondents' | 'document_types';

/** One type for all kinds. A correspondent and a document type do not have the fields of a tag. */
export type Label = Schemas['Correspondent'] &
  Partial<Pick<Schemas['Tag'], 'color' | 'parent' | 'is_inbox_tag'>> & { children?: Label[] };

/** The body of a request that creates or changes a label. */
export type LabelChange = Schemas['PatchedTagRequest'];

interface Kind {
  /** The word for this kind in the names of the rights. */
  right: string;
  /** The filter of the document list. */
  filter: string;
  /** The names that the fields of a document use. */
  names: { queryKey: readonly unknown[] };
}

export const kinds: Record<LabelKind, Kind> = {
  tags: { right: 'tag', filter: 'tags__id__all', names: tagsQuery },
  correspondents: { right: 'correspondent', filter: 'correspondent__id__in', names: correspondentsQuery },
  document_types: { right: 'documenttype', filter: 'document_type__id__in', names: documentTypesQuery },
};

export const rightTo = (action: 'view' | 'add' | 'change' | 'delete', kind: LabelKind): Right =>
  `${action}_${kinds[kind].right}`;

const lists = {
  tags: '/api/tags/',
  correspondents: '/api/correspondents/',
  document_types: '/api/document_types/',
} as const;

const single = {
  tags: '/api/tags/{id}/',
  correspondents: '/api/correspondents/{id}/',
  document_types: '/api/document_types/{id}/',
} as const;

/** Largest page that the API allows. */
const everything = 100_000;

export interface LabelQuestion {
  /** A part of the name. */
  name: string;
  order: LabelOrder | undefined;
  page: number;
  pageSize: number;
}

export interface LabelList {
  /** How many entries the pages count. For tags, these are only the ones at the top. */
  count: number;
  /** How many entries there are, with everything below them. */
  total: number;
  labels: Label[];
}

async function readLabels(
  kind: LabelKind,
  question: LabelQuestion,
  signal?: AbortSignal,
): Promise<LabelList> {
  const { name, order, page, pageSize } = question;
  const query = {
    ...withAccess,
    page: String(page),
    page_size: pageSize,
    ...(name && { name__icontains: name }),
    ...(order && { ordering: orderText(order) }),
    ...(kind === 'tags' && { is_top: true }),
    ...(kind === 'correspondents' && { last_correspondence: true }),
  };
  const answer = body(await api.GET(lists[kind], { params: { query }, ...(signal && { signal }) }));
  const { count, results } = answer;
  const total = 'display_count' in answer ? answer.display_count : undefined;
  return { count, total: total ?? count, labels: results };
}

/** Every list of labels begins with this key. */
export const labelLists = 'labels';

export const labelsQuery = (kind: LabelKind, question: LabelQuestion) =>
  queryOptions({
    queryKey: [labelLists, kind, question],
    queryFn: ({ signal }) => readLabels(kind, question, signal),
    placeholderData: keepPreviousData,
  });

/** All entries whose name contains this text, on every page. An empty text finds everything. */
export const allLabelsQuery = (kind: LabelKind, name: string) =>
  queryOptions({
    queryKey: [labelLists, kind, 'all', name],
    // Without the signal to stop. Another filter would otherwise end this request with an error for the user.
    queryFn: async () =>
      (await readLabels(kind, { name, order: undefined, page: 1, pageSize: everything })).labels,
    // A page that has just asked for them does not ask again at once.
    staleTime: 1000,
  });

/** One label, with the shared access and with what the user may do. */
export const readLabel = async (kind: LabelKind, id: number): Promise<Label> =>
  body(await api.GET(single[kind], { params: { path: { id }, query: { ...withAccess, full_perms: true } } }));

/**
 * The answer to these two can have nothing but the ID: whoever gives the label to somebody else does not see it
 * anymore.
 */
export const createLabel = async (
  kind: LabelKind,
  label: LabelChange & { name: string },
): Promise<{ id: number }> => body(await api.POST(lists[kind], { body: label }));

export const changeLabel = async (
  kind: LabelKind,
  id: number,
  change: LabelChange,
): Promise<{ id: number }> => body(await api.PATCH(single[kind], { params: { path: { id } }, body: change }));

/**
 * One change of many labels. The server does it for all of them or for none. `expected_ids` has everything that
 * the user knows of. The server refuses a deletion that would take more.
 */
export async function changeLabels(
  kind: LabelKind,
  objects: readonly number[],
  change:
    | { operation: 'delete'; expected_ids: number[] }
    | ({ operation: 'set_permissions'; merge: boolean } & Pick<
        Schemas['BulkEditObjectsRequest'],
        'owner' | 'permissions'
      >),
): Promise<{ changed: number[]; hidden: number[] }> {
  const { changed_ids = [], hidden_ids = [] } = body(
    await api.POST('/api/bulk_edit_objects/', {
      params: { query: { changed_ids: true } },
      body: { object_type: kind, objects: [...objects], ...change },
    }),
  );
  return { changed: changed_ids, hidden: hidden_ids };
}

/**
 * Loads everything again that shows labels: the lists, the names in the fields, and the documents, because a
 * tag brings the ones above it, and a deleted label leaves its documents. The promise ends with the names, so
 * that a field can show a new one.
 */
export async function loadLabelsAgain(queries: QueryClient, kind: LabelKind): Promise<void> {
  for (const key of ['documents', 'documents-state', 'document']) {
    void queries.invalidateQueries({ queryKey: [key] });
  }
  await Promise.all([
    queries.invalidateQueries({ queryKey: [labelLists, kind] }),
    queries.invalidateQueries({ queryKey: kinds[kind].names.queryKey }),
  ]);
}

/** The words of the server, for example that a tag of somebody else lies below. */
export const detailsOf = (error: unknown): string =>
  error instanceof RequestError ? Object.values(error.reasons).join(' ') : '';

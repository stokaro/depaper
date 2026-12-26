import { queryOptions } from '@tanstack/react-query';
import { api, body, type Counts, type Document, RequestError, type Tag } from '../../api/client.ts';
import { isAway } from '../../api/failure.ts';
import { idsAtOnce, matchingIds } from '../../api/queries.ts';
import { answerLimit } from '../../api/server-state.ts';
import type { Filters } from '../list-address.ts';
import type { Chosen } from '../selection/selection.ts';
import { bodyOf, type Change } from './change.ts';
import type { PageChange, QuarterTurns, Titles } from './pages.ts';

/** The documents of one change. A later click in the list does not change them. */
export interface Target {
  chosen: Chosen;
  /** From `membersOf`, for a choice of the whole list. */
  filters: Filters;
  /** The number that the user has seen. */
  count: number;
}

const documentsOf = ({ chosen: { isAll, ids }, filters }: Omit<Target, 'count'>) =>
  isAll ? { all: true, filters, excluded_documents: [...ids] } : { documents: [...ids] };

/** How many of these documents have each tag, each correspondent, and so on. */
const countsOf = async (target: Omit<Target, 'count'>, signal: AbortSignal): Promise<Counts> =>
  body(await api.POST('/api/documents/selection_data/', { body: documentsOf(target), signal }));

export const selectionQuery = (target: Omit<Target, 'count'>) =>
  queryOptions({
    queryKey: ['documents', 'selection', documentsOf(target)],
    queryFn: ({ signal }) => countsOf(target, signal),
  });

const chosenFields = [
  'id',
  'title',
  'mime_type',
  'archived_file_name',
  'root_document',
  'versions',
  'owner',
  'user_can_change',
] as const;

export type ChosenDocument = Pick<Document, (typeof chosenFields)[number]>;

/** These documents with their files, also the ones of other pages. One that is gone is missing. */
export const chosenQuery = (ids: readonly number[]) =>
  queryOptions({
    queryKey: ['documents', 'chosen', ids],
    queryFn: async ({ signal }): Promise<ReadonlyMap<number, ChosenDocument>> => {
      const parts = Array.from({ length: Math.ceil(ids.length / idsAtOnce) }, (_, index) =>
        ids.slice(index * idsAtOnce, (index + 1) * idsAtOnce),
      );
      const ask = async (part: readonly number[]) => {
        const query = { id__in: part.join(), page_size: idsAtOnce, fields: chosenFields.join() };
        return body(await api.GET('/api/documents/', { params: { query }, signal })).results;
      };
      const documents = (await Promise.all(parts.map(ask))).flat();
      return new Map(documents.map((document) => [document.id, document]));
    },
  });

/** Starts the change on the server, and returns the number of its task. */
async function startChange(target: Target, change: Change): Promise<string> {
  const { task_id } = body(
    await api.POST('/api/documents/bulk_edit/', {
      body: {
        ...documentsOf(target),
        ...(target.chosen.isAll && { expected_count: target.count }),
        ...bodyOf(change),
        from_webui: true,
      },
    }),
  );
  return task_id;
}

/** The number of documents now. */
async function numberOf({ chosen: { isAll, ids }, filters }: Target): Promise<number> {
  if (!isAll) return ids.size;
  const query = { ...filters, page_size: 1, fields: 'id' };
  const [{ count }, excluded] = await Promise.all([
    api.GET('/api/documents/', { params: { query } }).then(body),
    ids.size ? matchingIds(filters, [...ids]) : [],
  ]);
  return count - excluded.length;
}

/** The selection as it is now: the number of documents, and what they have. */
export interface Again {
  count: number;
  /** Only for a change that has a question about them. */
  counts?: Counts;
  /** The present tree, if the clicked tags mean something else in it. */
  tags?: ReadonlyMap<number, Tag>;
  /** What is left of the selection, and the documents that somebody has deleted or hidden. */
  chosen?: Chosen;
  gone?: readonly number[] | undefined;
}

export async function lookAgain(target: Target): Promise<Again> {
  const [count, counts] = await Promise.all([numberOf(target), countsOf(target, answerLimit())]);
  return { count, counts };
}

async function startTurn(documents: number[], degrees: QuarterTurns): Promise<string> {
  const { task_id } = body(
    await api.POST('/api/documents/rotate/', { body: { documents, degrees, from_webui: true } }),
  );
  return task_id;
}

async function startJoin({
  order,
  like,
  takesArchive,
  removesOld,
}: Extract<PageChange, { kind: 'join' }>): Promise<string> {
  const { task_id } = body(
    await api.POST('/api/documents/merge/', {
      body: {
        documents: [...order],
        metadata_document_id: like,
        archive_fallback: takesArchive,
        delete_originals: removesOld,
        from_webui: true,
      },
    }),
  );
  return task_id;
}

/** What the user can do with the selected documents. */
export type Work = Change | PageChange | { kind: 'delete' } | { kind: 'read' };

/**
 * The work has a task, or nothing has begun because the user has seen another selection or other tags. With
 * `documents`, the request has named each document.
 */
export type Started = { taskId: string; documents?: readonly number[] } | Again;

/** The server refuses the whole list when somebody has deleted or hidden a document. So this looks what is left. */
async function withoutGone({ chosen }: Target): Promise<Again | undefined> {
  if (chosen.isAll) return undefined;
  const found = new Set(await matchingIds({}, [...chosen.ids]));
  const [ids, gone] = [true, false].map((isLeft) => [...chosen.ids].filter((id) => found.has(id) === isLeft));
  if (!ids || !gone?.length) return undefined;
  return { count: ids.length, chosen: { isAll: false, ids: new Set(ids) }, gone };
}

/** The answer to a request that the server has refused, if the reason is that the selection is another one now. */
async function newSelection(target: Target, error: unknown): Promise<Again> {
  if (!(error instanceof RequestError)) throw error;
  if (error.status === 409) return { count: await numberOf(target) };
  if (!['refused', 'missing'].includes(error.kind)) throw error;
  const left = target.chosen.isAll
    ? await numberOf(target).then((count) => (count === target.count ? undefined : { count }))
    : await withoutGone(target);
  if (!left) throw error;
  return left;
}

/** The server did not say in time which documents are in the list. Nothing was sent. */
export class ListUnknown extends Error {}

async function wholeList(filters: Filters): Promise<number[]> {
  try {
    return await matchingIds(filters);
  } catch (error) {
    throw isAway(error) ? new ListUnknown() : error;
  }
}

/**
 * The request names each document. So no other one can come in between, and the page knows later which ones they
 * were.
 */
async function named(target: Target, start: (documents: number[]) => Promise<string>): Promise<Started> {
  const { chosen, filters, count } = target;
  const documents = chosen.isAll
    ? (await wholeList(filters)).filter((id) => !chosen.ids.has(id))
    : [...chosen.ids];
  if (documents.length !== count) return { count: documents.length };
  try {
    return { taskId: await start(documents), documents };
  } catch (error) {
    return newSelection(target, error).catch(() => {
      throw error;
    });
  }
}

async function startDeletion(documents: number[]): Promise<string> {
  const { task_id } = body(
    await api.POST('/api/documents/delete/', { body: { documents, from_webui: true } }),
  );
  return task_id;
}

async function read(target: Target): Promise<Started> {
  try {
    const { task_id } = body(
      await api.POST('/api/documents/reprocess/', {
        body: {
          ...documentsOf(target),
          ...(target.chosen.isAll && { expected_count: target.count }),
          from_webui: true,
        },
      }),
    );
    return { taskId: task_id };
  } catch (error) {
    return newSelection(target, error).catch(() => {
      throw error;
    });
  }
}

/** Starts the work on the server, but only for as many documents as the user has seen. */
export async function startWork(target: Target, work: Work): Promise<Started> {
  if (work.kind === 'turn') return named(target, (documents) => startTurn(documents, work.degrees));
  if (work.kind === 'delete') return named(target, startDeletion);
  if (work.kind === 'read') return read(target);
  if (work.kind === 'join') return { taskId: await startJoin(work) };
  try {
    return { taskId: await startChange(target, work) };
  } catch (error) {
    if (!(error instanceof RequestError && error.status === 409)) throw error;
    return lookAgain(target);
  }
}

/** The titles for a message. A document that is gone has none. */
export async function titlesOf(ids: readonly number[]): Promise<Titles> {
  if (!ids.length) return new Map();
  const query = { id__in: ids.join(), fields: 'id,title', page_size: ids.length };
  const { results } = body(await api.GET('/api/documents/', { params: { query }, signal: answerLimit() }));
  return new Map(results.map(({ id, title }) => [id, title ?? '']));
}

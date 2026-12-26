import { queryOptions } from '@tanstack/react-query';
import { api, body, type Counts, type Document, RequestError, type Tag } from '../../api/client.ts';
import { isAway } from '../../api/failure.ts';
import { idsAtOnce, matchingIds } from '../../api/queries.ts';
import { answerLimit } from '../../api/server-state.ts';
import { mostNamed } from '../../uploads/exceptions.ts';
import type { Filters } from '../list-address.ts';
import type { Chosen } from '../selection/selection.ts';
import { bodyOf, type Change } from './change.ts';
import type { PageChange, Titles } from './pages.ts';

/** The documents of one change. A later click in the list does not change them. */
export interface Target {
  chosen: Chosen;
  /** From `membersOf`, for a choice of the whole list. */
  filters: Filters;
  /** The number that the user has seen. */
  count: number;
  /** For a choice of the whole list: the documents that the question is about. Missing while nobody knows them. */
  ids?: readonly number[] | undefined;
}

type Choice = Pick<Target, 'chosen' | 'filters'>;

const documentsOf = ({ chosen: { isAll, ids }, filters }: Choice) =>
  isAll ? { all: true, filters, excluded_documents: [...ids] } : { documents: [...ids] };

/** How many of these documents have each tag, each correspondent, and so on. */
const countsOf = async (target: Choice, signal: AbortSignal): Promise<Counts> =>
  body(await api.POST('/api/documents/selection_data/', { body: documentsOf(target), signal }));

export const selectionQuery = (target: Choice) =>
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

/** The server did not say in time which documents are in the list. Nothing was sent. */
export class ListUnknown extends Error {}

/** The chosen documents at this moment. A list has the ones that match its filter now. */
async function documentsNow({ chosen: { isAll, ids }, filters }: Choice): Promise<number[]> {
  if (!isAll) return [...ids];
  try {
    return (await matchingIds(filters)).filter((id) => !ids.has(id));
  } catch (error) {
    throw isAway(error) ? new ListUnknown() : error;
  }
}

/** The documents of the whole list when a question opens. */
export const wholeListQuery = (target: Choice) =>
  queryOptions({
    queryKey: ['whole-list', documentsOf(target)],
    queryFn: () => documentsNow(target),
    // Each question begins with the present list.
    gcTime: 0,
    staleTime: 0,
  });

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
  /** For the whole list: its documents, the ones that are new in it, and the ones that have left it. */
  ids?: readonly number[];
  came?: readonly number[] | undefined;
  left?: readonly number[] | undefined;
  /** For the first ones of `came` and `left`. */
  titles?: Titles;
}

/** How the whole list differs from the one that the question was about. Undefined if it is the same. */
async function otherList(target: Target, now: readonly number[]): Promise<Again | undefined> {
  const { ids: asked, count } = target;
  // Without a question, the user has only seen the number.
  if (!asked) return now.length === count ? undefined : { count: now.length, ids: now };
  const [before, after] = [new Set(asked), new Set(now)];
  const came = now.filter((id) => !before.has(id));
  const left = asked.filter((id) => !after.has(id));
  if (!came.length && !left.length) return undefined;
  const named = [...came.slice(0, mostNamed), ...left.slice(0, mostNamed)];
  const titles = await titlesOf(named).catch(() => new Map<number, string>());
  return { count: now.length, ids: now, came, left, titles };
}

/** The present state of the selection, for a question that is another one now. */
export async function lookAgain(target: Target): Promise<Again> {
  const [now, counts] = await Promise.all([documentsNow(target), countsOf(target, answerLimit())]);
  const other = target.chosen.isAll ? await otherList(target, now) : undefined;
  return { count: now.length, ...(target.chosen.isAll && { ids: now }), ...other, counts };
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
 * The work has a task, or nothing has begun because the user has seen another selection or other tags.
 * `documents` are the ones in the request.
 */
export type Started = { taskId: string; documents?: readonly number[] } | Again;

/** Starts the work on exactly these documents, and returns the number of its task. */
async function start(documents: number[], work: Exclude<Work, { kind: 'join' }>): Promise<string> {
  const all = { documents, from_webui: true };
  if (work.kind === 'turn') {
    const { degrees } = work;
    return body(await api.POST('/api/documents/rotate/', { body: { ...all, degrees } })).task_id;
  }
  if (work.kind === 'delete') return body(await api.POST('/api/documents/delete/', { body: all })).task_id;
  if (work.kind === 'read') return body(await api.POST('/api/documents/reprocess/', { body: all })).task_id;
  return body(await api.POST('/api/documents/bulk_edit/', { body: { ...all, ...bodyOf(work) } })).task_id;
}

/** The server refuses the whole list when somebody has deleted or hidden a document. So this looks what is left. */
async function withoutGone({ chosen }: Target): Promise<Again | undefined> {
  if (chosen.isAll) return undefined;
  const found = new Set(await matchingIds({}, [...chosen.ids]));
  const [ids, gone] = [true, false].map((isLeft) => [...chosen.ids].filter((id) => found.has(id) === isLeft));
  if (!ids || !gone?.length) return undefined;
  return { count: ids.length, chosen: { isAll: false, ids: new Set(ids) }, gone };
}

/**
 * Starts the work on the server, on exactly the documents that the user has seen. The request names each one. So no
 * other document can come in between, and the page knows later which ones they were. `onSend` gets them right before
 * the request.
 */
export async function startWork(
  target: Target,
  work: Work,
  onSend?: (documents: readonly number[]) => void,
): Promise<Started> {
  if (work.kind === 'join') return { taskId: await startJoin(work) };
  const { isAll } = target.chosen;
  const hasCounts = !['turn', 'delete', 'read', 'access'].includes(work.kind);
  const askAgain = async (again: Again): Promise<Again> =>
    hasCounts ? { ...again, counts: await countsOf(target, answerLimit()) } : again;
  const documents = await documentsNow(target);
  const other = isAll ? await otherList(target, documents) : undefined;
  if (other) return askAgain(other);
  onSend?.(documents);
  try {
    return { taskId: await start(documents, work), documents };
  } catch (error) {
    const isRefused = error instanceof RequestError && ['refused', 'missing'].includes(error.kind);
    if (!isRefused) throw error;
    // Somebody can have deleted or hidden a document in the last moment. The server then refuses all of them.
    const now = isAll
      ? await documentsNow(target).then(
          (ids) => otherList({ ...target, ids: documents }, ids),
          () => undefined,
        )
      : await withoutGone(target).catch(() => undefined);
    if (!now) throw error;
    return askAgain(now);
  }
}

/** The titles for a message. A document that is gone has none. */
export async function titlesOf(ids: readonly number[]): Promise<Titles> {
  if (!ids.length) return new Map();
  const query = { id__in: ids.join(), fields: 'id,title', page_size: ids.length };
  const { results } = body(await api.GET('/api/documents/', { params: { query }, signal: answerLimit() }));
  return new Map(results.map(({ id, title }) => [id, title ?? '']));
}

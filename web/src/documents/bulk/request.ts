import { queryOptions } from '@tanstack/react-query';
import { api, body, type Counts, type Document, RequestError, type Tag } from '../../api/client.ts';
import { isAway } from '../../api/failure.ts';
import { idsAtOnce, listState, matchingIds } from '../../api/queries.ts';
import { answerLimit } from '../../api/server-state.ts';
import { mostNamed } from '../../uploads/exceptions.ts';
import { passwordOf } from '../../viewer/passwords.ts';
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
  /** For the same: what tells later whether the list is another one. */
  state?: string | undefined;
  /** The documents on the page when the question opens. */
  shown?: readonly number[] | undefined;
}

type Choice = Pick<Target, 'chosen' | 'filters'>;

/** The fields of a request that name the documents. */
export const documentsOf = ({ chosen: { isAll, ids }, filters }: Choice) =>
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

/** Reading new counts follows a refusal or a change of the list. No write is pending. */
const countsForReview = (target: Choice) =>
  countsOf(target, answerLimit()).catch((error) => {
    throw isAway(error) ? new ListUnknown() : error;
  });

/** The chosen documents at this moment. A list has the ones that match its filter now. */
async function documentsNow({ chosen: { isAll, ids }, filters }: Choice): Promise<number[]> {
  if (!isAll) return [...ids];
  try {
    return (await matchingIds(filters)).filter((id) => !ids.has(id));
  } catch (error) {
    throw isAway(error) ? new ListUnknown() : error;
  }
}

/**
 * The number of documents and the newest change. If both are the same later, the list is too, and this is little
 * work for the server. A swap without a change of a document would be missed. But a request names the documents of
 * the question, so also then it changes nothing else.
 */
async function stateNow({ filters }: Choice): Promise<string> {
  try {
    return JSON.stringify(await listState(filters));
  } catch (error) {
    throw isAway(error) ? new ListUnknown() : error;
  }
}

/** The state comes first. So a change between the two answers makes it an old one. */
async function listNow(target: Choice): Promise<{ state: string; ids: number[] }> {
  const state = await stateNow(target);
  return { state, ids: await documentsNow(target) };
}

interface Listed {
  state: string;
  ids: readonly number[];
  /** The list has changed since the user saw it. */
  other: Again | undefined;
}

/** The documents of the whole list when a question opens. */
export const wholeListQuery = (target: Target) =>
  queryOptions({
    queryKey: ['whole-list', documentsOf(target), target.count, target.shown],
    queryFn: async ({ client }): Promise<Listed> => {
      const now = await listNow(target);
      const other = await sinceSeen(target, now.ids);
      if (other) void client.invalidateQueries({ queryKey: ['documents'] });
      return { ...now, other };
    },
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
  state?: string;
  came?: readonly number[] | undefined;
  left?: readonly number[] | undefined;
  /** For the first ones of `came` and `left`. */
  titles?: Titles;
}

/** The titles for the first ones of both lists. */
const namesOf = (came: readonly number[], left: readonly number[]): Promise<Titles> =>
  titlesOf([...came.slice(0, mostNamed), ...left.slice(0, mostNamed)]).catch(() => new Map<number, string>());

/**
 * How the whole list differs from the one on the screen. A list on one page is known completely. Of a longer one,
 * the user has seen the number and the documents of this page.
 */
async function sinceSeen(
  { chosen, count, shown = [] }: Target,
  now: readonly number[],
): Promise<Again | undefined> {
  const seen = new Set(shown.filter((id) => !chosen.ids.has(id)));
  const present = new Set(now);
  const left = [...seen].filter((id) => !present.has(id));
  const came = seen.size === count ? now.filter((id) => !seen.has(id)) : [];
  if (now.length === count && !came.length && !left.length) return undefined;
  return { count: now.length, ids: now, came, left, titles: await namesOf(came, left) };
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
  return { count: now.length, ids: now, came, left, titles: await namesOf(came, left) };
}

/** The present state of the selection, for a question that is another one now. */
export async function lookAgain(target: Target): Promise<Again> {
  const { isAll } = target.chosen;
  const [now, counts] = await Promise.all([
    isAll ? listNow(target) : { ids: await documentsNow(target) },
    countsForReview(target),
  ]);
  const other = isAll ? await otherList(target, now.ids) : undefined;
  return { count: now.ids.length, ...(isAll && now), ...other, counts };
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
export type Work =
  | Change
  | PageChange
  | {
      kind: 'pdf';
      document: number;
      file: number;
      newest: number;
      operations: { page: number; rotate: number; doc: number }[] | null;
      version: boolean;
      copy: boolean;
      remove: boolean;
    }
  | { kind: 'versions'; root: number; order: readonly number[]; label: string; selected: number | undefined }
  | { kind: 'delete' }
  | { kind: 'read' }
  | { kind: 'zones'; template: number | null; single?: { id: number; version: number | null } }
  | { kind: 'workflow'; workflow: number; usesFilters: boolean };

/**
 * The work has a task, or nothing has begun because the user has seen another selection or other tags.
 * `documents` are the ones in the request.
 */
export type Started = { taskId: string; documents?: readonly number[] } | { skipped: true } | Again;

/** Starts the work on exactly these documents, and returns the number of its task. */
async function start(
  documents: number[],
  work: Exclude<Work, { kind: 'join' | 'versions' | 'pdf' }>,
): Promise<string | undefined> {
  const all = { documents, from_webui: true };
  if (work.kind === 'zones') {
    const choice = work.template === null ? {} : { template: work.template };
    if (work.single) {
      const { id, version } = work.single;
      const query = version === null ? {} : { version };
      const result = body(
        await api.POST('/api/documents/{id}/run-zone-ocr/', {
          params: { path: { id }, query },
          body: { ...choice, from_webui: true },
        }),
      );
      return 'task_id' in result ? result.task_id : undefined;
    }
    return body(await api.POST('/api/documents/run_zone_ocr/', { body: { ...all, ...choice } })).task_id;
  }
  if (work.kind === 'turn') {
    const { degrees } = work;
    return body(await api.POST('/api/documents/rotate/', { body: { ...all, degrees } })).task_id;
  }
  if (work.kind === 'delete') return body(await api.POST('/api/documents/delete/', { body: all })).task_id;
  if (work.kind === 'read') return body(await api.POST('/api/documents/reprocess/', { body: all })).task_id;
  if (work.kind === 'workflow') {
    const parameters = { workflow: work.workflow, filter_documents: work.usesFilters };
    return body(
      await api.POST('/api/documents/bulk_edit/', { body: { ...all, method: 'run_workflow', parameters } }),
    ).task_id;
  }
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
  if (work.kind === 'pdf') {
    const params = { path: { id: work.document } };
    const source = {
      documents: [work.file],
      source_mode: 'explicit_selection' as const,
      current_version_id: work.newest,
      from_webui: true,
      update_document: work.version,
      delete_original: work.remove,
      include_metadata: work.copy,
    };
    if (work.operations) {
      const request = { ...source, operations: work.operations };
      return {
        taskId: body(await api.POST('/api/documents/{id}/edit_pdf/', { params, body: request })).task_id,
      };
    }
    // Keep the password out of the mutation cache, task records and notices.
    const password = passwordOf(work.file);
    if (!password) throw new RequestError(404);
    const request = { ...source, password };
    return {
      taskId: body(await api.POST('/api/documents/{id}/remove_password/', { params, body: request })).task_id,
    };
  }
  if (work.kind === 'versions') {
    const documents = [work.root, ...work.order];
    const { task_id } = body(
      await api.POST('/api/documents/merge_as_versions/', {
        body: {
          documents,
          root_document_id: work.root,
          ...(work.label && { version_label: work.label }),
          from_webui: true,
        },
      }),
    );
    return { taskId: task_id, documents };
  }
  const { isAll } = target.chosen;
  const hasCounts = !['turn', 'delete', 'read', 'access', 'workflow', 'zones'].includes(work.kind);
  const askAgain = async (again: Again): Promise<Again> =>
    hasCounts ? { ...again, counts: await countsForReview(target) } : again;
  const isSame = isAll && target.ids && (await stateNow(target)) === target.state;
  const now = isSame
    ? { ids: [...(target.ids ?? [])] }
    : isAll
      ? await listNow(target)
      : { ids: await documentsNow(target) };
  const documents = now.ids;
  const other = isAll && !isSame ? await otherList(target, documents) : undefined;
  if (other) return askAgain({ ...now, ...other });
  onSend?.(documents);
  try {
    const taskId = await start(documents, work);
    return taskId === undefined ? { skipped: true } : { taskId, documents };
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

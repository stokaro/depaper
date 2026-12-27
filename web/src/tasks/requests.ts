import { keepPreviousData, type QueryClient, queryOptions } from '@tanstack/react-query';
import { api, body } from '../api/client.ts';
import { tasks } from '../api/queries.ts';
import type { components, paths } from '../api/schema.ts';
import { answerLimit } from '../api/server-state.ts';
import { type Group, groups, statusOf, type TaskParameters } from './address.ts';

type Schemas = components['schemas'];
export type Task = Schemas['Task'];
type ListParameters = NonNullable<paths['/api/tasks/']['get']['parameters']['query']>;
type CountParameters = NonNullable<paths['/api/tasks/status_counts/']['get']['parameters']['query']>;

/** The overview shows so many entries of each group. */
export const inOverview = 10;
/** One group alone shows so many on a page. */
export const onPage = 25;

/** A type from an address can be one that this server does not know. The server says so. */
const listOf = ({ task_type, trigger_source, ...others }: TaskParameters) => ({
  ...others,
  ...(task_type && { task_type: [task_type] as ListParameters['task_type'] }),
  ...(trigger_source && { trigger_source: [trigger_source] as ListParameters['trigger_source'] }),
});

/** The simple list belongs to version 9 of the API, and the interface asks for version 10. */
const pageOf = (answer: Schemas['PaginatedTaskList'] | unknown[]): { count: number; entries: Task[] } =>
  'results' in answer ? { count: answer.count, entries: answer.results } : { count: 0, entries: [] };

export const tasksQuery = (group: Group, parameters: TaskParameters, page: number, pageSize: number) =>
  queryOptions({
    queryKey: [tasks, 'list', group, parameters, page, pageSize],
    queryFn: async ({ signal }) => {
      const query: ListParameters = {
        ...listOf(parameters),
        status: [...statusOf[group]],
        page: String(page),
        page_size: pageSize,
      };
      const limited = AbortSignal.any([signal, answerLimit()]);
      return pageOf(body(await api.GET('/api/tasks/', { params: { query }, signal: limited })));
    },
    placeholderData: keepPreviousData,
  });

const readCounts = async (query: CountParameters, signal?: AbortSignal) =>
  body(await api.GET('/api/tasks/status_counts/', { params: { query }, ...(signal && { signal }) }));

/** How many entries each group has, and each type and each source. */
export const countsQuery = (parameters: TaskParameters) =>
  queryOptions({
    queryKey: [tasks, 'counts', parameters],
    queryFn: ({ signal }) =>
      readCounts({ ...listOf(parameters), with_choices: true }, AbortSignal.any([signal, answerLimit()])),
    placeholderData: keepPreviousData,
  });

/** What the user is asked about: all entries of these groups that have ended until now. */
export interface Ended {
  count: number;
  failed: number;
  filters: Record<string, unknown>;
}

/**
 * Counts the entries that a question is about. What ends while the question is open does not belong to them, so
 * nobody dismisses a failure that was not in the number.
 */
export async function readEnded(shown: Group | undefined, parameters: TaskParameters): Promise<Ended> {
  const status = groups
    .filter((group) => group !== 'in_progress' && (!shown || shown === group))
    .flatMap((group) => [...statusOf[group]]);
  const query: ListParameters = { ...listOf(parameters), status, ordering: '-date_done', page_size: 1 };
  const [last] = pageOf(body(await api.GET('/api/tasks/', { params: { query } }))).entries;
  if (!last) return { count: 0, failed: 0, filters: {} };
  // Tasks with an unknown end are the last ones, and pass each time. An old installation can have them. If there
  // is no other one, the first moment of all keeps out what ends from now on.
  const until = { date_done_before: last.date_done ?? '1970-01-01T00:00:00Z' };
  const counts = await readCounts({ ...listOf(parameters), ...until });
  const failed = shown === 'completed' ? 0 : counts.needs_attention;
  return {
    count: failed + (shown === 'needs_attention' ? 0 : counts.completed),
    failed,
    filters: { ...parameters, status, ...until },
  };
}

/** Hides these entries, and returns how many they were. The tasks and their documents stay. */
export const dismiss = async (which: Schemas['AcknowledgeTasksRequest']): Promise<number> =>
  body(await api.POST('/api/tasks/acknowledge/', { body: which })).result;

/** Also the number in the navigation. */
export const loadTasksAgain = (queries: QueryClient): Promise<void> =>
  queries.invalidateQueries({ queryKey: [tasks] });

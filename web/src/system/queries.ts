import { queryOptions } from '@tanstack/react-query';
import { api, body, RequestError } from '../api/client.ts';
import { answerLimit } from '../api/server-state.ts';
import type { Job } from './parts.ts';

/** One look of the server counts for five seconds, so asking more often tells nothing new. */
const pause = 5_000;

export const deniedStatus = (error: unknown) =>
  error instanceof RequestError && (error.kind === 'forbidden' || error.kind === 'signed-out');

export const systemStatusQuery = (isWatched: boolean) =>
  queryOptions({
    queryKey: ['system-status'],
    queryFn: async ({ signal, client, queryKey }) => {
      try {
        return body(await api.GET('/api/status/', { signal: AbortSignal.any([signal, answerLimit()]) }));
      } catch (error) {
        // A later network failure must not make an old, refused report available again.
        if (deniedStatus(error)) client.setQueryData(queryKey, null);
        throw error;
      }
    },
    refetchInterval: ({ state }) => isWatched && !deniedStatus(state.error) && pause,
    retry: false,
    // The button and the dialog say it themselves.
    meta: { isUnnoticed: true },
  });

export async function startJob(task_type: Job): Promise<string> {
  return body(await api.POST('/api/tasks/run/', { body: { task_type } })).task_id;
}

/** Whether the task with this number still waits or runs. */
export const runningQuery = (task_id: string | undefined) =>
  queryOptions({
    queryKey: ['system-status', 'job', task_id],
    queryFn: async ({ signal }) => {
      const query = { task_id: task_id ?? '', page_size: 1 };
      const limited = AbortSignal.any([signal, answerLimit()]);
      const answer = body(await api.GET('/api/tasks/', { params: { query }, signal: limited }));
      const [task] = 'results' in answer ? answer.results : [];
      return !!task && ['pending', 'started'].includes(task.status);
    },
    enabled: task_id !== undefined,
    retry: false,
    refetchInterval: ({ state }) => !state.error && state.data !== false && 2_000,
    meta: { isUnnoticed: true },
  });

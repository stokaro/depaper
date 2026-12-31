import { type QueryClient, queryOptions } from '@tanstack/react-query';
import { allPages } from '../api/all-pages.ts';
import { api, body, RequestError } from '../api/client.ts';
import { textOf } from '../api/failure.ts';
import { myselfQuery } from '../api/queries.ts';
import type { components } from '../api/schema.ts';
import { answerLimit } from '../api/server-state.ts';
import type { Workflow, WorkflowFields } from './workflow.ts';

type Schemas = components['schemas'];

const workflows = 'workflows';

/** In the order in which they run. */
export const workflowsQuery = queryOptions({
  queryKey: [workflows],
  queryFn: () =>
    allPages(async (page) => body(await api.GET('/api/workflows/', { params: { query: { ...page } } }))),
});

export const readWorkflow = async (id: number): Promise<Workflow> =>
  body(await api.GET('/api/workflows/{id}/', { params: { path: { id } }, signal: answerLimit() }));

export const createWorkflow = async (workflow: Schemas['WorkflowRequest']) =>
  body(await api.POST('/api/workflows/', { body: workflow }));

export const changeWorkflow = async (id: number, change: Schemas['PatchedWorkflowRequest']) =>
  body(await api.PATCH('/api/workflows/{id}/', { params: { path: { id } }, body: change }));

export const deleteWorkflow = async (id: number) =>
  void body(await api.DELETE('/api/workflows/{id}/', { params: { path: { id } } }));

export async function loadWorkflowsAgain(queries: QueryClient) {
  // A saved change can invalidate local approval of automatic suggestions.
  await Promise.all([
    queries.invalidateQueries({ queryKey: [workflows] }),
    queries.invalidateQueries({ queryKey: myselfQuery.queryKey }),
  ]);
}

export type PartName = 'triggers' | 'actions';

/**
 * The reasons of the server for one entry, by the names of the fields. Its answer has the position of the entry as
 * the key. The fields of a mail and of a webhook stand one level deeper, and get their own names here.
 */
export function reasonsAt(error: unknown, part: PartName, position: number): Record<string, string> {
  if (!(error instanceof RequestError)) return {};
  const parts = (error.answer as Partial<Record<string, unknown>> | undefined)?.[part];
  if (!parts || typeof parts !== 'object' || Array.isArray(parts)) return {};
  const reasons = (parts as Record<string, unknown>)[String(position)];
  if (!reasons || typeof reasons !== 'object' || Array.isArray(reasons)) return {};
  return Object.fromEntries(
    Object.entries(reasons).flatMap(([name, reason]) => {
      const isNested =
        (name === 'email' || name === 'webhook') &&
        !!reason &&
        typeof reason === 'object' &&
        !Array.isArray(reason);
      return isNested
        ? Object.entries(reason as object).map(([inner, one]) => [inner, textOf(one)])
        : [[name, textOf(reason)]];
    }),
  );
}

/** The entries with a reason, by their keys. The server names the positions in the list that it got. */
export const refusedKeys = (error: unknown, part: PartName, sent: WorkflowFields | undefined): number[] =>
  (sent?.[part].entries ?? [])
    .filter((_, position) => Object.keys(reasonsAt(error, part, position)).length > 0)
    .map(({ key }) => key);

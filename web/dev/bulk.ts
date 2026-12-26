/** Changes of many documents in the synthetic archive. The work begins after the answer, as on the server. */

import { randomUUID } from 'node:crypto';
import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';
import { accessOf, changeDocument, type Document, nobody } from './changes.ts';
import { filtered, selectionData } from './list.ts';

type Schemas = components['schemas'];
type Body = Schemas['BulkEditDocumentsRequest'];
type Parameters = NonNullable<Body['parameters']>;

interface Reader {
  id: number;
  rights: string[] | undefined;
}

/** Milliseconds. A change of more documents than `many` is a slow one, so that a test can look at the wait. */
const pause = { usual: 100, long: 3000 };
const many = 100;

const refused = (reason: string, status = 400) =>
  Response.json(status === 400 ? { non_field_errors: [reason] } : { detail: reason }, { status });

/** The change for one document, in the form that a change of a single document has. */
function changeFor(document: Document, method: Body['method'], parameters: Parameters): object {
  switch (method) {
    case 'modify_tags': {
      const { add_tags: added = [], remove_tags = [] } = parameters;
      const kept = document.tags.filter((id) => !remove_tags.includes(id));
      return {
        tags: [...new Set([...kept, ...added])],
        remove_tags: remove_tags.filter((id) => !added.includes(id)),
      };
    }
    case 'modify_custom_fields': {
      const added = Object.entries((parameters.add_custom_fields ?? {}) as Record<string, unknown>);
      const gone = [...added.map(([id]) => Number(id)), ...(parameters.remove_custom_fields ?? [])];
      const kept = document.custom_fields.filter(({ field }) => !gone.includes(field));
      return { custom_fields: [...kept, ...added.map(([id, value]) => ({ field: Number(id), value }))] };
    }
    case 'set_permissions': {
      const { set_permissions: lists, owner, merge = false } = parameters;
      const before = document.permissions ?? nobody;
      const joined = (way: 'view' | 'change', kind: 'users' | 'groups') => [
        ...new Set([...(merge ? (before[way]?.[kind] ?? []) : []), ...(lists?.[way]?.[kind] ?? [])]),
      ];
      const holders = (way: 'view' | 'change') => ({
        users: joined(way, 'users'),
        groups: joined(way, 'groups'),
      });
      const isFree = !merge || document.owner === null;
      return {
        ...(lists && { set_permissions: { view: holders('view'), change: holders('change') } }),
        ...(owner !== undefined && isFree && { owner }),
      };
    }
    default:
      return parameters;
  }
}

export function createBulkChanges(archive: Archive) {
  const listeners = new Set<{ reader: number; send: (message: object) => void }>();
  const tasks = new Map<string, Partial<Schemas['Task']>>();

  /** The documents of the request, or the reason against it. */
  const chosen = ({ all, documents, filters, excluded_documents, expected_count }: Body, reader: Reader) => {
    const seen = archive.documents.filter((one) => accessOf(one, reader.id, reader.rights).view);
    if (!all) {
      const found = seen.filter(({ id }) => documents?.includes(id));
      const isComplete = found.length > 0 && found.length === documents?.length;
      return isComplete ? found : refused('The list names a document that does not exist.');
    }
    const query = new URLSearchParams(filters as Record<string, string> | undefined);
    const found = filtered({ ...archive, documents: seen }, query).filter(
      ({ id }) => !excluded_documents?.includes(id),
    );
    return expected_count != null && expected_count !== found.length
      ? refused(`The selection has ${found.length} documents, and you expect ${expected_count}.`, 409)
      : found;
  };

  return {
    state(body: Body, reader: Reader): Response {
      const found = chosen(body, reader);
      return found instanceof Response ? found : Response.json(selectionData(archive, found));
    },

    start(body: Body, reader: Reader): Response {
      const found = chosen(body, reader);
      if (found instanceof Response) return found;
      const { method, parameters = {} } = body;
      const right = method === 'set_permissions' ? 'share' : 'change';
      if (found.some((one) => !accessOf(one, reader.id, reader.rights)[right]))
        return refused('Your rights for one of these documents do not allow this. Nothing was changed.', 403);
      const task_id = randomUUID();
      const task: Partial<Schemas['Task']> = { id: 5000 + tasks.size, task_id, status: 'pending' };
      tasks.set(task_id, { ...task, input_data: {} });
      const finish = () => {
        const problems = found.flatMap(
          (one) => changeDocument(archive, one, changeFor(one, method, parameters)) ?? [],
        );
        const error = problems.length ? JSON.stringify(problems[0]) : '';
        const status = error ? 'failure' : 'success';
        tasks.set(task_id, { ...task, status, input_data: {}, result_data: { error_message: error } });
        const data = { task_id, status, operation: method, error };
        for (const listener of listeners) {
          for (const { id, modified } of found)
            listener.send({ type: 'document_updated', data: { document_id: id, modified } });
          if (listener.reader === reader.id) listener.send({ type: 'bulk_operation_status', data });
        }
      };
      setTimeout(finish, found.length > many ? pause.long : pause.usual);
      return Response.json({ result: 'OK', task_id });
    },

    tasks(query: URLSearchParams): Partial<Schemas['Task']>[] {
      const task = tasks.get(query.get('task_id') ?? '');
      return task ? [task] : [];
    },

    listen(reader: number, send: (message: object) => void): () => void {
      const listener = { reader, send };
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

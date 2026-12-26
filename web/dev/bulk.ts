/** Changes of many documents in the synthetic archive. The work begins after the answer, as on the server. */

import { randomUUID } from 'node:crypto';
import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';
import { accessOf, changeDocument, type Document, nobody } from './changes.ts';
import type { Imports } from './imports.ts';
import { filtered, selectionData } from './list.ts';
import { join, turn, type Work } from './pages.ts';
import type { Trash } from './trash.ts';

type Schemas = components['schemas'];
type Body = Schemas['BulkEditDocumentsRequest'];
type Parameters = NonNullable<Body['parameters']>;
type Selection = Omit<Body, 'method' | 'parameters'>;

interface Reader {
  id: number;
  rights: string[] | undefined;
}

/** Milliseconds. A change of more documents than `many` is a slow one, so that a test can look at the wait. */
const pause = { usual: 100, long: 3000 };
const many = 100;

const refused = (reason: string, status = 400) =>
  Response.json(status === 400 ? { non_field_errors: [reason] } : { detail: reason }, { status });

const forbidden = () =>
  refused('Your rights for one of these documents do not allow this. Nothing was changed.', 403);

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

export function createBulkChanges(archive: Archive, imports: Imports, trash: Trash) {
  const listeners = new Set<{ reader: number; send: (message: object) => void }>();
  const tasks = new Map<string, Partial<Schemas['Task']>>();

  /** The documents of the request, or the reason against it. */
  const chosen = (
    { all, documents, filters, excluded_documents, expected_count }: Selection,
    reader: Reader,
  ) => {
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

  const tellChanged = ({ id, modified }: Document) => {
    for (const { send } of listeners) send({ type: 'document_updated', data: { document_id: id, modified } });
  };

  /** Does the work after the answer, and tells this user about its end. */
  const run = (operation: string, count: number, reader: Reader, work: () => Work): Response => {
    const task_id = randomUUID();
    const task: Partial<Schemas['Task']> = { id: 5000 + tasks.size, task_id, status: 'pending' };
    tasks.set(task_id, { ...task, input_data: {} });
    const finish = () => {
      const { error = '', result } = work();
      const status = error ? 'failure' : 'success';
      tasks.set(task_id, {
        ...task,
        status,
        input_data: {},
        result_data: { error_message: error, ...result },
      });
      const data = { task_id, status, operation, error };
      for (const listener of listeners)
        if (listener.reader === reader.id) listener.send({ type: 'bulk_operation_status', data });
    };
    setTimeout(finish, count > many ? pause.long : pause.usual);
    return Response.json({ result: 'OK', task_id });
  };

  return {
    rotate(body: Schemas['RotateDocumentsRequest'], reader: Reader): Response {
      const found = chosen(body as Selection, reader);
      if (found instanceof Response) return found;
      if (found.some((one) => !accessOf(one, reader.id, reader.rights).share)) return forbidden();
      const work = () => turn(found, { archive, imports, trash, reader: reader.id, tell: tellChanged });
      return run('rotate', found.length, reader, work);
    },

    merge(body: Schemas['MergeDocumentsRequest'], reader: Reader): Response {
      const found = chosen(body as Selection, reader);
      if (found instanceof Response) return found;
      const mayAll = ({ id, rights }: Reader) =>
        found.every((one) => {
          const may = accessOf(one, id, rights);
          return may.change && (!body.delete_originals || may.delete);
        });
      if (!mayAll(reader) || reader.rights?.includes('add_document') === false) return forbidden();
      // The order of the request is the order of the pages.
      const inOrder = body.documents.flatMap((id) => found.find((one) => one.id === id) ?? []);
      const work = () =>
        join(inOrder, body, { archive, imports, trash, reader: reader.id, tell: tellChanged });
      return run('merge', found.length, reader, work);
    },

    state(body: Body, reader: Reader): Response {
      const found = chosen(body, reader);
      return found instanceof Response ? found : Response.json(selectionData(archive, found));
    },

    start(body: Body, reader: Reader): Response {
      const found = chosen(body, reader);
      if (found instanceof Response) return found;
      const { method, parameters = {} } = body;
      const right = method === 'set_permissions' ? 'share' : 'change';
      if (found.some((one) => !accessOf(one, reader.id, reader.rights)[right])) return forbidden();
      return run(method, found.length, reader, () => {
        const problems = found.flatMap(
          (one) => changeDocument(archive, one, changeFor(one, method, parameters)) ?? [],
        );
        found.forEach(tellChanged);
        return problems.length ? { error: JSON.stringify(problems[0]) } : {};
      });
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

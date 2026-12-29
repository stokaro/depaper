/** Changes of many documents in the synthetic archive. The work begins after the answer, as on the server. */

import { randomUUID } from 'node:crypto';
import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';
import { accessOf, changeDocument, type Document, nobody } from './changes.ts';
import type { Imports } from './imports.ts';
import { filtered, selectionData } from './list.ts';
import { addVersion, join, turn, type Work } from './pages.ts';
import type { Trash } from './trash.ts';

type Schemas = components['schemas'];
type Body = Schemas['BulkEditDocumentsRequest'];
type Parameters = NonNullable<Body['parameters']>;
type Selection = Omit<Body, 'method' | 'parameters'>;

interface Reader {
  id: number;
  rights: string[] | undefined;
}

/** Milliseconds for each document that is read again. */
const reading = 400;
/** A document with this title cannot be read again. */
const unreadable = 'Unreadable';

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

export function createBulkChanges(
  archive: Archive,
  imports: Imports,
  trash: Trash,
  earlierTexts: Map<number, string>,
) {
  const listeners = new Set<{ reader: number; send: (message: object) => void }>();
  const tasks = new Map<string, Partial<Schemas['Task']>>();
  /** One for each document that is read again, one after the other. */
  const readings: { document: Document; created: number; end: number; hasFailed: boolean }[] = [];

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
    const task: Partial<Schemas['Task']> = {
      id: 5000 + tasks.size,
      task_id,
      status: 'pending',
      date_started: new Date().toISOString(),
    };
    tasks.set(task_id, { ...task, input_data: {} });
    const finish = () => {
      const { error = '', result } = work();
      const status = error ? 'failure' : 'success';
      tasks.set(task_id, {
        ...task,
        status,
        date_done: new Date().toISOString(),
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
    pdf(
      operation: string,
      document: number,
      body: Schemas['DocumentEditPdfRequest'] | Schemas['DocumentRemovePdfPasswordRequest'],
      reader: Reader,
    ): Response {
      const record = archive.documents.find((one) => one.id === document);
      if (
        !record ||
        record.versions[0]?.id !== body.current_version_id ||
        !record.versions.some((file) => file.id === body.documents[0])
      )
        return refused('The document has changed.', 404);
      const access = accessOf(record, reader.id, reader.rights);
      if (!access.share || (body.delete_original && !access.delete)) return forbidden();
      // Only a real archive runs qpdf. The test server reports the handoff to the import queue.
      return run(operation, 1, reader, () => ({ result: { left_out: [] } }));
    },

    rotate(body: Schemas['RotateDocumentsRequest'], reader: Reader): Response {
      const found = chosen(body as Selection, reader);
      if (found instanceof Response) return found;
      if (found.some((one) => !accessOf(one, reader.id, reader.rights).share)) return forbidden();
      const work = () => turn(found, { archive, imports, trash, reader: reader.id, tell: tellChanged });
      return run('rotate', found.length, reader, work);
    },

    versions(body: Schemas['MergeDocumentsAsVersionsRequest'], reader: Reader): Response {
      const found = chosen(body as Selection, reader);
      if (found instanceof Response) return found;
      const root = found.find((one) => one.id === body.root_document_id);
      const others = body.documents.flatMap((id) => found.find((one) => one.id === id && one !== root) ?? []);
      if (!root || !others.length || others.some((one) => one.versions.length > 1))
        return refused('Choose single files to add.');
      for (const one of found) {
        const access = accessOf(one, reader.id, reader.rights);
        if (!access.change || !access.delete) return forbidden();
      }
      const work = () => {
        if (found.some((one) => !archive.documents.includes(one))) return { error: 'A document is gone.' };
        for (const one of others) {
          earlierTexts.set(root.versions[0]?.id ?? root.id, root.content);
          addVersion(root, one.mime_type, !!one.archived_file_name);
          const file = root.versions[0];
          if (file) Object.assign(file, { id: one.id, version_label: body.version_label ?? null });
          root.content = one.content;
          archive.documents.splice(archive.documents.indexOf(one), 1);
        }
        tellChanged(root);
        return {};
      };
      return run('merge_as_versions', found.length, reader, work);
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

    /** The test server sends a receipt for the form. Only the real server writes a ZIP file. */
    download(form: FormData, reader: Reader): Response {
      const wish = {
        all: form.get('all') === 'true',
        documents: form.getAll('documents').map(Number),
        filters: JSON.parse(String(form.get('filters') ?? '{}')),
        excluded_documents: form.getAll('excluded_documents').map(Number),
      };
      const found = chosen(wish, reader);
      if (found instanceof Response) return found;
      const ids = found.map(({ id }) => id);
      const receipt = { ids, files: form.get('content'), folders: form.get('follow_formatting') === 'true' };
      return new Response(JSON.stringify(receipt), {
        headers: {
          'Content-Type': 'application/zip',
          'Content-Disposition': 'attachment; filename="documents.zip"',
        },
      });
    },

    delete(body: Schemas['DeleteDocumentsRequest'], reader: Reader): Response {
      const found = chosen(body as Selection, reader);
      if (found instanceof Response) return found;
      if (found.some((one) => !accessOf(one, reader.id, reader.rights).delete)) return forbidden();
      return run('delete', found.length, reader, () => {
        for (const document of found) trash.add(document, reader.id);
        return {};
      });
    },

    reprocess(body: Schemas['ReprocessDocumentsRequest'], reader: Reader): Response {
      const found = chosen(body as Selection, reader);
      if (found instanceof Response) return found;
      if (found.some((one) => !accessOf(one, reader.id, reader.rights).change)) return forbidden();
      return run('reprocess', found.length, reader, () => {
        const created = Date.now();
        found.forEach((document, index) => {
          const hasFailed = document.title === unreadable;
          const end = created + (index + 1) * reading;
          readings.push({ document, created, end, hasFailed });
          // The time of the last change stays, as on the server.
          if (hasFailed) return;
          setTimeout(() => {
            document.content = `Read again: ${document.content}`;
            tellChanged(document);
          }, end - created);
        });
        return {};
      });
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
      if (query.get('task_type') === 'reprocess_document') {
        const [from, to] = ['after', 'before'].map((side) =>
          Date.parse(query.get(`date_created_${side}`) ?? ''),
        );
        const wanted = query.getAll('status');
        return readings
          .filter(({ created }) => !(created < Number(from)) && !(created > Number(to)))
          .map(({ document, end, hasFailed }, index) => ({
            id: 7000 + index,
            status: Date.now() < end ? ('pending' as const) : hasFailed ? ('failure' as const) : 'success',
            related_document_ids: Date.now() < end ? [] : [document.id],
            result_data: hasFailed
              ? { error_message: 'The document stays as it was. The file is damaged.' }
              : null,
          }))
          .filter(({ status }) => !query.has('is_complete') || status === 'pending')
          .filter(({ status }) => !wanted.length || wanted.includes(status));
      }
      const task = tasks.get(query.get('task_id') ?? '');
      return task ? [task] : [];
    },

    tellChanged,
    listen(reader: number, send: (message: object) => void): () => void {
      const listener = { reader, send };
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
}

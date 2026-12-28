/** The trash of the synthetic archive. */

import { type Archive, completeDocument } from './archive.ts';
import { accessOf, type Document } from './changes.ts';
import { workflowParts } from './workflows.ts';

const hour = 60 * 60 * 1000;

/**
 * A user with a number from here on begins with a trash of their own, and sees nothing else in it. The last
 * three digits are the number of documents. So each test can have one, and no other test changes it.
 */
export const firstWithTrash = 1_000_000;

/** What the server adds to the preferences of each user. Nobody stores it. */
export const serverSettings = {
  trash_delay: 30,
  trash_cleanup_enabled: true,
  auditlog_enabled: true,
  email_enabled: true,
  app_title: null,
  app_logo: null,
  time_zone: 'UTC',
  workflow_parts: workflowParts,
  depaper_version: '0.1.0',
};

/** The document `index` was deleted an hour and `index` days ago. */
const deleted = (id: number, index: number, owner: number | null): Document =>
  completeDocument({
    id,
    title: `Old letter ${index + 1}`,
    created: '2026-03-09',
    deleted_at: new Date(Date.now() - (index * 24 + 1) * hour).toISOString(),
    tags: [1],
    custom_fields: [{ field: 1, value: `K-${index + 1}` }],
    owner,
  });

interface Change {
  action?: 'restore' | 'empty';
  documents?: number[];
}

export type Trash = ReturnType<typeof createTrash>;

export function createTrash(archive: Archive) {
  const common = [0, 3, 12, 29, 30].map((days, index) => deleted(950_001 + index, days, null));
  const own = new Map<number, Document[]>();
  /** Documents of a test that has restored them. They have an address and are not in the list. */
  const restored = new Map<number, Document>();
  const listeners = new Set<{ reader: number; send: (message: object) => void }>();
  const tell = (reader: number, message: object) =>
    listeners.forEach((listener) => {
      if (listener.reader === reader) listener.send(message);
    });

  const of = (reader: number): Document[] => {
    if (reader < firstWithTrash) return common;
    const known = own.get(reader);
    if (known) return known;
    const created = Array.from({ length: reader % 1000 }, (_, index) =>
      deleted(reader * 1000 + index, index, reader),
    );
    own.set(reader, created);
    return created;
  };

  const restorations = new Map<number, { owner: number; status: string; result: object }>();
  const trash = {
    startRestore(reader: number, rights: string[] | undefined, { documents = [] }: Change): Response {
      if (rights?.includes('delete_document') === false) {
        return Response.json({ detail: 'Your rights do not allow this.' }, { status: 403 });
      }
      const id = restorations.size + 1;
      const task = { owner: reader, status: 'pending', result: {} };
      restorations.set(id, task);
      setTimeout(async () => {
        const found = new Set(of(reader).map((entry) => entry.id));
        const answer = trash.change(reader, rights, {
          action: 'restore',
          documents: documents.filter((id) => found.has(id)),
        });
        task.status = answer.ok ? 'success' : 'failure';
        task.result = answer.ok
          ? { document_count: (await answer.json()).doc_ids.length }
          : { error_message: 'Your rights do not allow this.' };
      }, 30);
      return Response.json({ id, task_id: `restore-${id}` });
    },

    restoreStatus(reader: number, id: number): Response {
      const task = restorations.get(id);
      if (task?.owner !== reader) return Response.json({ detail: 'Not found.' }, { status: 404 });
      return Response.json({ status: task.status, result: task.result });
    },

    list(reader: number, rights: string[] | undefined, query: URLSearchParams): object[] {
      const seen = of(reader)
        .filter((document) => rights === undefined || [null, reader].includes(document.owner))
        .toSorted((one, other) => Date.parse(other.deleted_at ?? '') - Date.parse(one.deleted_at ?? ''))
        .map((document) => ({
          ...document,
          // As from the server, only for who asks for it.
          ...(query.get('user_access') === 'true' && { user_access: accessOf(document, reader, rights) }),
        }));
      const fields = query.get('fields')?.split(',');
      if (!fields) return seen;
      return seen.map((entry) =>
        Object.fromEntries(Object.entries(entry).filter(([name]) => fields.includes(name))),
      );
    },

    change(reader: number, rights: string[] | undefined, { action, documents }: Change): Response {
      const entries = of(reader);
      const chosen = documents?.map((id) => entries.find((entry) => entry.id === id)) ?? [...entries];
      if (chosen.some((entry) => !entry)) {
        return Response.json({ documents: ['Not all of these are in the trash.'] }, { status: 400 });
      }
      const all = chosen.filter((entry) => entry !== undefined);
      if (all.some((entry) => !accessOf(entry, reader, rights).delete)) {
        return Response.json({ detail: 'Your rights do not allow this.' }, { status: 403 });
      }
      for (const entry of all) {
        entries.splice(entries.indexOf(entry), 1);
        if (action !== 'restore') continue;
        entry.deleted_at = null;
        if (reader < firstWithTrash) archive.documents.push(entry);
        else restored.set(entry.id, entry);
        tell(reader, { type: 'document_updated', data: { document_id: entry.id } });
      }
      return Response.json({ result: 'OK', doc_ids: all.map(({ id }) => id) });
    },

    add(document: Document, reader: number): void {
      const place = archive.documents.indexOf(document);
      if (place >= 0) archive.documents.splice(place, 1);
      restored.delete(document.id);
      document.deleted_at = new Date().toISOString();
      of(reader).push(document);
      tell(reader, { type: 'documents_deleted', data: { documents: [document.id] } });
    },

    /** A document in the trash has an address only for its file. */
    document(id: number, reader: number, isFile: boolean): Document | undefined {
      return restored.get(id) ?? (isFile ? of(reader).find((entry) => entry.id === id) : undefined);
    },

    listen(reader: number, send: (message: object) => void): () => void {
      const listener = { reader, send };
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
  return trash;
}

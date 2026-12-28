/** The notes, the history and the file data of a document, as the server answers them (docs/documents.md). */

import { createHash } from 'node:crypto';
import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';
import { accessOf, type Document } from './changes.ts';
import { fileAnswer } from './files.ts';

type Schemas = components['schemas'];
type Entry = Schemas['LogEntry'];
type Changes = Entry['changes'];

const json = (body: unknown, status = 200): Response => Response.json(body, { status });
const refused = (status: number, reasons: object): Response => json(reasons, status);

/** Who asks, and with which rights. An administrator has no list of them. */
export interface Reader {
  id: number;
  rights: string[] | undefined;
}

/** The fields whose old and new value stand in the history as texts. */
const compared = [
  'title',
  'created',
  'correspondent',
  'document_type',
  'storage_path',
  'archive_serial_number',
  'content',
  'owner',
] as const;

const asText = (value: unknown) => (value === null || value === '' ? 'None' : String(value));

export function createNotes(archive: Archive) {
  const entries = new Map<number, Entry[]>();
  let lastEntry = 100_000;
  let lastNote = 0;
  const nameOf = (id: number) => archive.users.find((user) => user.id === id)?.username ?? '';

  const record = (document: Document, { id }: Reader, changes: Changes) => {
    lastEntry += 1;
    const actor = { id, username: nameOf(id) };
    const entry = { id: lastEntry, timestamp: new Date().toISOString(), action: 'update', changes, actor };
    entries.set(document.id, [entry, ...(entries.get(document.id) ?? [])]);
  };

  /** Each change has a new time, so that every page sees that there is something new. */
  const touch = (document: Document) => {
    const next = Math.max(Date.now(), Date.parse(document.modified) + 1);
    document.modified = new Date(next).toISOString();
  };

  const add = async (document: Document, reader: Reader, request: Request): Promise<Response> => {
    const { note = '', format = 'plain' } = (await request.json()) as { note?: string; format?: string };
    if (!note.trim()) return refused(400, { note: ['This field may not be empty.'] });
    lastNote += 1;
    const user = archive.users.find(({ id }) => id === reader.id) ?? null;
    const created = new Date().toISOString();
    document.notes = [...document.notes, { id: lastNote, note: note.trim(), format, created, user }];
    touch(document);
    record(document, reader, { 'Note Added': ['None', lastNote] });
    return json(document.notes);
  };

  const remove = (document: Document, reader: Reader, url: URL): Response => {
    const id = Number(url.searchParams.get('id'));
    if (!document.notes.some((note) => note.id === id)) return refused(404, { detail: 'Not found.' });
    document.notes = document.notes.filter((note) => note.id !== id);
    touch(document);
    record(document, reader, { 'Note Deleted': [id, 'None'] });
    return json(document.notes);
  };

  const answerNotes = (document: Document, reader: Reader, request: Request) => {
    if (request.method === 'GET') return json(document.notes);
    const right = request.method === 'POST' ? 'add_note' : 'delete_note';
    const mayChange = accessOf(document, reader.id, reader.rights).change;
    if (!mayChange || reader.rights?.includes(right) === false)
      return refused(403, { detail: 'You may not do this.' });
    return request.method === 'POST'
      ? add(document, reader, request)
      : remove(document, reader, new URL(request.url));
  };

  const answerHistory = (document: Document, reader: Reader) => {
    const mayRead = reader.rights?.includes('view_logentry') !== false;
    if (!mayRead || !accessOf(document, reader.id, reader.rights).share)
      return refused(403, { detail: 'You may not do this.' });
    const first: Entry = {
      id: document.id,
      timestamp: document.added,
      action: 'create',
      changes: {
        id: ['None', String(document.id)],
        title: ['None', asText(document.title)],
        added: ['None', document.added.replace('T', ' ').replace('Z', '')],
        original_filename: ['None', document.original_file_name],
        notes: ['None', 'documents.Note.None'],
      },
      actor: null,
    };
    return json([...(entries.get(document.id) ?? []), first]);
  };

  const answerMetadata = async (document: Document) => {
    const address = new Request('http://localhost/?original=true');
    const file = await fileAnswer(document, '', 'download', address)?.arrayBuffer();
    const content = Buffer.from(file ?? new ArrayBuffer(0));
    const data: Schemas['Metadata'] = {
      original_checksum: createHash('sha256').update(content).digest('hex'),
      original_size: content.length,
      original_mime_type: document.mime_type,
      media_filename: `2026/${document.original_file_name}`,
      has_archive_version: document.archived_file_name !== null,
      original_metadata: [
        { namespace: 'http://purl.org/dc/elements/1.1/', prefix: 'dc', key: 'title', value: document.title },
        { namespace: '', prefix: '', key: 'Producer', value: 'Depaper test files' },
      ],
      archive_checksum: null,
      archive_media_filename: null,
      original_filename: document.original_file_name,
      archive_size: null,
      archive_metadata: null,
      lang: 'en',
      barcodes: [],
    };
    return json(data);
  };

  return {
    /** Notes in the history that a mail with this document has left. */
    noteMail: (document: Document, reader: Reader, addresses: string) =>
      record(document, reader, { 'Email Sent': ['None', addresses] }),
    /** The answer to these parts of a document, or nothing for another address. */
    answer: async (
      document: Document,
      reader: Reader,
      part: string | undefined,
      request: Request,
    ): Promise<Response | undefined> => {
      if (part === 'notes') return answerNotes(document, reader, request);
      if (part === 'history') return answerHistory(document, reader);
      return part === 'metadata' ? answerMetadata(document) : undefined;
    },
    /** Compares a document with the state before a change, and writes an entry for each difference. */
    compare: (before: Document, after: Document, reader: Reader) => {
      const changes = compared.flatMap((name) =>
        before[name] === after[name] ? [] : [[name, [asText(before[name]), asText(after[name])]]],
      );
      if (changes.length) record(after, reader, Object.fromEntries(changes));
      const tags = (operation: string, from: number[], other: number[]) => {
        const objects = from
          .filter((id) => !other.includes(id))
          .flatMap((id) => archive.tags.find((tag) => tag.id === id)?.name ?? []);
        if (objects.length) record(after, reader, { tags: { type: 'm2m', operation, objects } });
      };
      tags('add', after.tags, before.tags);
      tags('delete', before.tags, after.tags);
      for (const { field, value } of after.custom_fields) {
        const old = before.custom_fields.find((one) => one.field === field);
        const name = archive.customFields.find(({ id }) => id === field)?.name;
        if (JSON.stringify(old?.value) !== JSON.stringify(value) && name)
          record(after, reader, {
            custom_fields: { type: 'custom_field', field: name, value: asText(value) },
          });
      }
    },
  };
}

/** The changes of a document in words. The API has them as data (docs/documents.md, "History"). */

import type { Document } from '../../api/client.ts';
import type { components } from '../../api/schema.ts';
import type { MessageId, Translate } from '../../text/catalog.ts';
import type { Formats } from '../../text/formats.ts';
import type { Names } from '../names.ts';
import { tagNames } from '../tag-words.ts';

export type Entry = components['schemas']['LogEntry'];

/** One change: what it is about, and mostly the new value. */
export interface HistoryLine {
  name: string;
  value?: string;
  /** What was there before, if the server knows it. */
  before?: string;
}

interface Context {
  text: Translate;
  dates: Formats;
  names: Names;
  versions: Document['versions'];
}

/** Longer texts are cut, so that one entry does not fill the page. */
export function shorten(text: string, longest = 100): string {
  const line = text
    .slice(0, 20 * longest)
    .replace(/\s+/g, ' ')
    .trim();
  // One sign can have two places in a text.
  const signs = [...line];
  return signs.length > longest ? `${signs.slice(0, longest).join('').trimEnd()}…` : line;
}

/** The server writes this word for "no value", as the reference does. */
const isNothing = (value: unknown) => value == null || value === '' || value === 'None';

/** Python writes a time without its zone, which is always UTC. */
function timeOf(value: string): string | undefined {
  const [, day, time, zone] =
    /^(\d{4}-\d\d-\d\d)[ T](\d\d:\d\d:\d\d(?:\.\d+)?)(Z|[+-]\d\d:\d\d)?$/.exec(value) ?? [];
  return day && `${day}T${time}${zone ?? 'Z'}`;
}

type Write = (value: string, context: Context) => string;

const asTime: Write = (value, { dates }) => {
  const time = timeOf(value);
  return time ? dates.time(time) : value;
};
/** An old entry can have a time here too. */
const asDay: Write = (value, { dates }) =>
  /^\d{4}-\d\d-\d\d/.test(value) ? dates.day(value.slice(0, 10)) : value;
const asName =
  (kind: 'correspondent' | 'document_type' | 'storage_path' | 'owner'): Write =>
  (value, { names, text }) =>
    // While the names are still on their way, nobody knows whether this one is private.
    names[kind] === undefined
      ? '…'
      : (names[kind]?.get(Number(value))?.name ?? text('gone-or-private', { id: value }));

const fields: Readonly<Record<string, readonly [name: MessageId, write?: Write]>> = {
  title: ['field-title'],
  created: ['field-created', asDay],
  correspondent: ['field-correspondent', asName('correspondent')],
  document_type: ['field-type', asName('document_type')],
  storage_path: ['field-path', asName('storage_path')],
  owner: ['column-owner', asName('owner')],
  archive_serial_number: ['field-serial'],
  content: ['section-content'],
  added: ['column-added', asTime],
  page_count: ['column-pages'],
  original_filename: ['file-original-name'],
  filename: ['file-place'],
  archive_filename: ['file-archive-place'],
  mime_type: ['file-type'],
  checksum: ['file-checksum'],
  archive_checksum: ['file-archive-checksum'],
  deleted_at: ['history-deleted-at', asTime],
  restored_at: ['history-restored-at', asTime],
};

/** The number of the document itself. The page shows it at the top. */
const isKnownAnyway = (name: string) => name === 'id';

/** An old installation has a text without a meaning for what belongs to a new document. */
const isMeaningless = (value: unknown) => typeof value === 'string' && /^\w+\.\w+\.None$/.test(value);

function fieldLine(name: string, change: unknown, context: Context): HistoryLine | undefined {
  const [before, after] = Array.isArray(change) ? change : [undefined, change];
  if (isKnownAnyway(name) || isMeaningless(after) || (isNothing(before) && isNothing(after)))
    return undefined;
  const [label, write] = fields[name] ?? [];
  const words = (value: unknown) => {
    const whole = typeof value === 'object' ? JSON.stringify(value) : String(value);
    return shorten(write ? write(whole, context) : whole);
  };
  return {
    name: label ? context.text(label as 'field-title') : name,
    value: isNothing(after) ? context.text('history-nothing') : words(after),
    ...(!isNothing(before) && { before: words(before) }),
  };
}

/** The tags of an entry. Old entries of an action on many documents have the IDs before and after it. */
function tagLines(change: unknown, { text, names }: Context): HistoryLine[] {
  const line = (isNew: boolean, value: string) =>
    value ? [{ name: text(isNew ? 'history-tags-added' : 'history-tags-removed'), value }] : [];
  if (Array.isArray(change)) {
    const [before, after] = change.map((ids) => (Array.isArray(ids) ? ids.map(Number) : []));
    const missing = (from: number[] = [], other: number[] = []) =>
      tagNames(
        from.filter((id) => !other.includes(id)),
        names.tag,
        text,
      );
    return [...line(true, missing(after, before)), ...line(false, missing(before, after))];
  }
  const {
    operation,
    objects = [],
    hidden = 0,
  } = change as {
    operation?: string;
    objects?: string[];
    hidden?: number;
  };
  const gone = hidden > 0 ? [text('history-hidden-tags', { count: hidden })] : [];
  return line(operation === 'add', [...objects, ...gone].join(', '));
}

function customLine(change: unknown, { text }: Context): HistoryLine {
  const { field, value } = change as { field?: string; value?: unknown };
  // The server leaves out the name and the value if the user may not see custom fields.
  if (!field) return { name: text('history-private-field') };
  return { name: field, value: isNothing(value) ? text('history-nothing') : shorten(String(value)) };
}

/** The changes with a name of their own. */
const others: Readonly<Record<string, (change: unknown[], context: Context) => HistoryLine>> = {
  'Note Added': (_, { text }) => ({ name: text('history-note-added') }),
  'Note Deleted': (_, { text }) => ({ name: text('history-note-deleted') }),
  // All of them: only this line says who has got the document.
  'Email Sent': ([, addresses], { text }) => ({ name: text('history-mail'), value: String(addresses) }),
  'Share Link Added': (_, { text }) => ({ name: text('history-share-link-added') }),
  'Share Link Deleted': (_, { text }) => ({ name: text('history-share-link-deleted') }),
  'Version Added': ([, id], context) => ({
    name: context.text('history-version-added'),
    ...versionOf(id, context),
  }),
  'Version Deleted': (_, { text }) => ({ name: text('history-version-deleted') }),
  'Version Label': ([before, after], { text }) => ({
    name: text('history-version-label'),
    value: isNothing(after) ? text('history-nothing') : shorten(String(after)),
    ...(!isNothing(before) && { before: shorten(String(before)) }),
  }),
  'Merged As Versions': ([, ids], { text }) => ({
    name: text('history-merged', { count: Array.isArray(ids) ? ids.length : 1 }),
  }),
};

function versionOf(id: unknown, { versions }: Context): { value?: string } {
  const label = versions.find((version) => version.id === Number(id))?.version_label;
  return label ? { value: label } : {};
}

/** All changes of one entry. */
export function linesOf({ changes }: Pick<Entry, 'changes'>, context: Context): HistoryLine[] {
  return Object.entries(changes).flatMap(([name, change]) => {
    if (name === 'tags' && typeof change === 'object' && change) return tagLines(change, context);
    if (name === 'custom_fields' && typeof change === 'object' && change)
      return [customLine(change, context)];
    const known = others[name];
    if (known) return [known(Array.isArray(change) ? change : [], context)];
    return fieldLine(name, change, context) ?? [];
  });
}

/**
 * The kind of a change. A new value in a custom field has the kind `create` too, but for the user it is a
 * change of the document.
 */
export function kindOf({ action, changes }: Pick<Entry, 'action' | 'changes'>): MessageId {
  if (action !== 'create' || 'custom_fields' in changes) return 'history-changed';
  return 'history-created';
}

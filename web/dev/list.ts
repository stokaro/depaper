/** The filters, the order and the counts of the synthetic document list. */

import type { components } from '../src/api/schema.ts';
import { daysOf } from '../src/documents/filters/days.ts';
import { dateNames, periodIn, restOf } from '../src/documents/filters/query.ts';
import type { Archive } from './archive.ts';

type Document = components['schemas']['Document'];
type Test = (document: Document) => boolean;

const ids = (value: string) => value.split(',').map(Number);
const isOn = (value: string) => ['true', '1'].includes(value.toLowerCase());
const plain = (text: string) => text.toLowerCase();

/** All words are somewhere in the text. The real server knows much more about words (docs/search.md). */
const hasWords = (text: string, words: string) =>
  plain(words)
    .split(/\s+/)
    .every((word) => plain(text).includes(word));

const oneOf = {
  correspondent: (document: Document) => document.correspondent,
  document_type: (document: Document) => document.document_type,
  storage_path: (document: Document) => document.storage_path,
  owner: (document: Document) => document.owner,
};

function labelTest(name: string, value: string): Test | undefined {
  const [, field, test] = /^(correspondent|document_type|storage_path|owner)__(.+)$/.exec(name) ?? [];
  if (!field) return undefined;
  const read = oneOf[field as keyof typeof oneOf];
  if (test === 'isnull') return (document) => (read(document) === null) === isOn(value);
  if (test === 'id' || test === 'id__in') return (document) => ids(value).includes(read(document) ?? 0);
  if (test === 'id__none') return (document) => !ids(value).includes(read(document) ?? 0);
  return undefined;
}

/**
 * The words of a query, and its periods. This server has the days of the interface, in UTC. So it cannot show that
 * they are the right ones. `proxies/dates.spec.ts` compares them with the real server.
 */
function queryTest(query: string): Test {
  const today = new Date().toISOString().slice(0, 10);
  const limits = dateNames.flatMap((date) => {
    const period = periodIn(query, date);
    return period ? [{ date, ...daysOf(period, today) }] : [];
  });
  const words = restOf(query);
  return (document) =>
    hasWords(`${document.title}\n${document.content}`, words) &&
    limits.every(({ date, from, to }) => {
      const day = document[date].slice(0, 10);
      return day >= from && day <= to;
    });
}

/** Words of these documents with this beginning, the most frequent first. */
export function wordsWith(documents: Document[], beginning: string): string[] {
  const counts = new Map<string, number>();
  for (const { title, content } of documents)
    for (const word of new Set(plain(`${title}\n${content}`).match(/[\p{L}\p{N}]+/gu)))
      if (word.startsWith(plain(beginning))) counts.set(word, (counts.get(word) ?? 0) + 1);
  const words = [...counts].sort(([one, count], [other, more]) => more - count || (one < other ? -1 : 1));
  return words.slice(0, 10).map(([word]) => word);
}

const customValue = (document: Document, id: number) =>
  document.custom_fields.find(({ field }) => field === id)?.value;

type Condition = [field: number, operator: 'exists' | 'exact', value: unknown];

/** The interface sends only one AND or OR of conditions. The real server has more operators, and queries in queries. */
function fitsFields(document: Document, query: string): boolean {
  const [all, conditions] = JSON.parse(query) as ['AND' | 'OR', Condition[]];
  const fits = ([field, operator, wanted]: Condition) => {
    const value = customValue(document, field);
    return operator === 'exists' ? (value !== undefined) === wanted : value === wanted;
  };
  return all === 'AND' ? conditions.every(fits) : conditions.some(fits);
}

/** The filters that the tests of the interface use. The real server has more. */
function testOf(name: string, value: string, archive: Archive): Test | undefined {
  const inbox = () => archive.tags.filter((tag) => tag.is_inbox_tag).map(({ id }) => id);
  const serial = (document: Document) => document.archive_serial_number;
  const tests: Record<string, Test> = {
    title__icontains: ({ title }) => plain(title).includes(plain(value)),
    text: ({ title, content }) => hasWords(`${title}\n${content}`, value),
    title_search: ({ title }) => hasWords(title, value),
    query: queryTest(value),
    // The browser tests exercise navigation and source exclusion. The server ranks matches.
    more_like_id: ({ id }) => id !== Number(value),
    title_content: ({ title, content }) => plain(`${title}\n${content}`).includes(plain(value)),
    mime_type: ({ mime_type: type }) => plain(type).includes(plain(value)),
    tags__id__all: ({ tags }) => ids(value).every((id) => tags.includes(id)),
    tags__id__in: ({ tags }) => ids(value).some((id) => tags.includes(id)),
    tags__id__none: ({ tags }) => !ids(value).some((id) => tags.includes(id)),
    is_tagged: ({ tags }) => tags.length > 0 === isOn(value),
    is_in_inbox: ({ tags }) => inbox().some((id) => tags.includes(id)) === isOn(value),
    archive_serial_number: (document) => serial(document) === Number(value),
    archive_serial_number__isnull: (document) => (serial(document) === null) === isOn(value),
    archive_serial_number__gt: (document) => (serial(document) ?? 0) > Number(value),
    archive_serial_number__lt: (document) => (serial(document) ?? Number.POSITIVE_INFINITY) < Number(value),
    has_duplicates: ({ duplicate_documents: copies }) => copies.length > 0 === isOn(value),
    id__in: ({ id }) => ids(value).includes(id),
    custom_field_query: (document) => fitsFields(document, value),
    created__month: ({ created }) => Number(created.slice(5, 7)) === Number(value),
    created__date__gte: ({ created }) => created >= value,
    created__date__lte: ({ created }) => created <= value,
    added__date__gte: ({ added }) => added.slice(0, 10) >= value,
    added__date__lte: ({ added }) => added.slice(0, 10) <= value,
    shared_by__id: ({ owner, is_shared_by_requester }) =>
      owner !== null && ids(value).includes(owner) && is_shared_by_requester === true,
  };
  return labelTest(name, value) ?? (Object.hasOwn(tests, name) ? tests[name] : undefined);
}

export function filtered(archive: Archive, query: URLSearchParams): Document[] {
  const tests = [...query].flatMap(([name, value]) => (value && testOf(name, value, archive)) || []);
  return archive.documents.filter((document) => tests.every((test) => test(document)));
}

const asHtml = (text: string) =>
  text.replace(
    /[&<>"]/g,
    (sign) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[sign] ?? sign,
  );

/** What the server adds to a document that a search has found: the place with a whole word, as HTML. */
export function withHit(document: Document, query: URLSearchParams, rank: number): Document {
  if (query.has('more_like_id')) {
    return Object.assign({}, document, {
      __search_hit__: { score: 0, rank, highlights: '', note_highlights: null },
    });
  }
  const [word] = plain(query.get('text') || restOf(query.get('query') ?? '') || '').split(/\s+/);
  if (!word) return document;
  const { content } = document;
  const start = plain(` ${content} `).indexOf(` ${word} `);
  const end = start + word.length;
  const highlights =
    start < 0
      ? ''
      : `${asHtml(content.slice(Math.max(0, start - 80), start))}<b>${asHtml(content.slice(start, end))}</b>` +
        asHtml(content.slice(end, end + 80));
  return Object.assign({}, document, {
    __search_hit__: { score: 1, rank: 0, highlights, note_highlights: '' },
  });
}

export function sorted(archive: Archive, documents: Document[], ordering: string): Document[] {
  const descending = ordering.startsWith('-');
  const field = ordering.replace(/^-/, '');
  const names = (list: { id: number; name: string }[]) => new Map(list.map(({ id, name }) => [id, name]));
  const labels = {
    correspondent__name: [names(archive.correspondents), oneOf.correspondent],
    document_type__name: [names(archive.documentTypes), oneOf.document_type],
    storage_path__name: [names(archive.storagePaths), oneOf.storage_path],
  } as const;
  const value = (document: Document): string | number | undefined => {
    const [, custom] = /^custom_field_(\d+)$/.exec(field) ?? [];
    if (custom) {
      const stored = customValue(document, Number(custom));
      const [, amount] = /^[A-Z]{3}(-?[\d.]+)$/.exec(String(stored)) ?? [];
      return amount ? Number(amount) : (stored as string | number | undefined);
    }
    if (Object.hasOwn(labels, field)) {
      const [name, read] = labels[field as keyof typeof labels];
      return name.get(read(document) ?? 0);
    }
    return (document as Record<string, unknown>)[field] as string | number | undefined;
  };
  const { compare } = new Intl.Collator('en');
  return documents
    .map((document) => ({ document, key: value(document) ?? null }))
    .sort((left, right) => {
      if (left.key === null || right.key === null)
        return Number(left.key === null) - Number(right.key === null);
      const order =
        typeof left.key === 'number' ? left.key - Number(right.key) : compare(left.key, String(right.key));
      return (descending ? -order : order) || right.document.id - left.document.id;
    })
    .map(({ document }) => document);
}

export function selectionData(
  archive: Archive,
  documents: Document[],
): components['schemas']['SelectionData'] {
  const count = (labels: { id: number }[], read: (document: Document) => (number | null)[]) => {
    const counts = new Map<number, number>();
    for (const document of documents)
      for (const id of read(document)) if (id) counts.set(id, (counts.get(id) ?? 0) + 1);
    return labels.map(({ id }) => ({ id, document_count: counts.get(id) ?? 0 }));
  };
  return {
    selected_correspondents: count(archive.correspondents, ({ correspondent }) => [correspondent]),
    selected_tags: count(archive.tags, ({ tags }) => tags),
    selected_document_types: count(archive.documentTypes, ({ document_type: type }) => [type]),
    selected_storage_paths: count(archive.storagePaths, ({ storage_path: path }) => [path]),
    selected_custom_fields: count(archive.customFields, ({ custom_fields: fields }) =>
      fields.map(({ field }) => field),
    ),
  };
}

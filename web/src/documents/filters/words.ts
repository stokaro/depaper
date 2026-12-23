import { documentParameters } from '../../api/parameters.ts';
import type { Language, MessageId } from '../../text/catalog.ts';
import type { Dates } from '../dates.ts';
import type { Names } from '../names.ts';

/** The words for the first part of a parameter. Everything after it is the test. */
const fields = {
  id: 'filter-id',
  title: 'column-title',
  title_search: 'column-title',
  content: 'filter-content',
  title_content: 'search-text',
  text: 'search-text',
  search: 'filter-search',
  query: 'search-query',
  original_filename: 'filter-file-name',
  checksum: 'filter-checksum',
  mime_type: 'search-type',
  correspondent: 'column-correspondent',
  document_type: 'field-type',
  storage_path: 'column-path',
  tags: 'column-tags',
  owner: 'column-owner',
  shared_by: 'filter-shared-by',
  custom_fields: 'title-custom-fields',
  custom_field_query: 'title-custom-fields',
  archive_serial_number: 'search-serial',
  created: 'column-created',
  added: 'column-added',
  modified: 'column-modified',
} as const satisfies Record<string, MessageId>;

/** The filters that only know yes and no. */
const answers: Record<string, [yes: MessageId, no: MessageId]> = {
  is_in_inbox: ['filter-inbox', 'filter-not-inbox'],
  is_tagged: ['filter-tagged', 'filter-no-tags'],
  has_duplicates: ['duplicates-with', 'duplicates-without'],
  has_custom_fields: ['filter-custom-fields', 'filter-no-custom-fields'],
  correspondent__isnull: ['filter-no-correspondent', 'filter-any-correspondent'],
  document_type__isnull: ['filter-no-type', 'filter-any-type'],
  storage_path__isnull: ['filter-no-path', 'filter-any-path'],
  owner__isnull: ['filter-no-owner', 'filter-any-owner'],
  archive_serial_number__isnull: ['filter-no-serial', 'filter-any-serial'],
};

const texts = {
  istartswith: 'filter-starts',
  iendswith: 'filter-ends',
  icontains: 'filter-contains',
  iexact: 'filter-exactly',
} as const satisfies Record<string, MessageId>;

const lists = {
  id: 'filter-is',
  id__in: 'filter-is',
  in: 'filter-is',
  id__all: 'filter-all-of',
  id__none: 'filter-is-not',
} as const satisfies Record<string, MessageId>;

const dateLimits = {
  gt: 'filter-after',
  gte: 'filter-from',
  lt: 'filter-before',
  lte: 'filter-until',
} as const satisfies Record<string, MessageId>;

const numberLimits = {
  gt: 'filter-above',
  gte: 'filter-at-least',
  lt: 'filter-below',
  lte: 'filter-at-most',
} as const satisfies Record<string, MessageId>;

const has = <Known extends object>(known: Known, name: PropertyKey): name is keyof Known =>
  Object.hasOwn(known, name);

const pattern = new RegExp(`^(${Object.keys(fields).join('|')})(?:__(?:(?:name|date)__)?(.+))?$`);

const isDate = (value: string, kind: string | undefined) =>
  !Number.isNaN(Date.parse(value)) && (kind === 'date-time' || /^\d{4}-\d\d-\d\d$/.test(value));

/** Says in words what a parameter of the address means. The name of the parameter is the last resort. */
export function wordsOf(
  name: string,
  value: string,
  { text, code, dates, names }: Language & { dates: Dates; names: Names },
): string {
  const answer = has(answers, name) && answers[name];
  if (answer) return text(answer[value === 'false' ? 1 : 0] as 'filter-inbox');

  const [, key = '', test = 'in'] = pattern.exec(name) ?? [];
  if (!has(fields, key)) return `${name} = ${value}`;
  const field = text(fields[key]);
  if (has(texts, test)) return text(texts[test], { field, value });
  if (has(lists, test)) {
    const kind = { tags: 'tag', shared_by: 'owner' }[key as string] ?? key;
    const known = has(names, kind) ? names[kind] : undefined;
    const pointsTo = has(names, kind) || kind === 'custom_fields';
    const nameOf = (id: string) => known?.get(Number(id))?.name ?? (pointsTo ? `ID ${id}` : id);
    const isList = pointsTo || key === 'id';
    const parts = isList ? value.split(',').map((part) => nameOf(part.trim())) : [value];
    return text(lists[test], { field, value: parts.join(', ') });
  }
  if (test === 'year') return text('filter-year', { field, date: value });
  if (test === 'day') return text('filter-day', { field, day: value });
  if (test === 'month') {
    const first = new Date(Date.UTC(2000, Number(value) - 1));
    const isMonth = /^\d+$/.test(value) && Number(value) >= 1 && Number(value) <= 12;
    const month = isMonth
      ? new Intl.DateTimeFormat(code, { month: 'long', timeZone: 'UTC' }).format(first)
      : value;
    return text('filter-month', { field, month });
  }
  if (!has(dateLimits, test)) return `${name} = ${value}`;
  if (key === 'archive_serial_number') return text(numberLimits[test], { field, value });
  const kind = documentParameters[name];
  const date = !isDate(value, kind) ? value : kind === 'date-time' ? dates.time(value) : dates.day(value);
  return text(dateLimits[test], { field, date });
}

import type { CustomField } from '../api/client.ts';
import type { Filters } from '../documents/list-address.ts';
import type { Typed } from '../parts/choice-fields.tsx';

type Kind = CustomField['data_type'];
export type Join = 'OR' | 'AND' | 'NOT';
export interface Group {
  key: number;
  join: Join;
  items: (Group | Line)[];
}
export interface Line {
  key: number;
  field: number | string | null;
  op: string;
  // A query from the address can have values outside the choices of the editor.
  value: unknown;
  // An API client can deliberately ask about an empty string or an empty list.
  keptEmpty?: boolean;
  title?: Typed | undefined;
}

const comparisons = ['exact', 'gt', 'gte', 'lt', 'lte'] as const;
const choices = {
  string: ['exact', 'icontains'],
  url: ['exact', 'icontains'],
  longtext: ['icontains'],
  integer: comparisons,
  float: comparisons,
  monetary: ['exact', 'icontains', 'gt', 'gte', 'lt', 'lte'],
  date: ['exact', 'gte', 'lte'],
  boolean: ['exact'],
  select: ['exact', 'in'],
  documentlink: ['contains'],
} as const satisfies Record<Kind, readonly string[]>;

export type Operator = 'exists' | 'isnull' | (typeof choices)[Kind][number];
export const operators = (kind: Kind): Operator[] => ['exists', 'isnull', ...choices[kind]];
export const yesOrNo = (op: string) => op === 'exists' || op === 'isnull';

export const emptyLine = (key: number): Line => ({ key, field: null, op: 'exists', value: true });
export const blank = (key = 0): Group => ({ key, join: 'OR', items: [emptyLine(0)] });

export function changeOperator(line: Line, op: string): Line {
  return { key: line.key, field: line.field, op, value: yesOrNo(op) ? true : null };
}

export function changeField(line: Line, field: number, kind: Kind): Line {
  const op = operators(kind).find((word) => word === line.op) ?? 'exists';
  return changeOperator({ ...line, field }, op);
}

function partOf(query: unknown, key: number): Group | Line | undefined {
  if (!Array.isArray(query)) return;
  const [field, op, value] = query;
  if (
    query.length === 3 &&
    (typeof field === 'number' || typeof field === 'string') &&
    typeof op === 'string' &&
    (value === null || typeof value !== 'object' || Array.isArray(value))
  )
    return { key, field, op, value, keptEmpty: value === '' || (Array.isArray(value) && !value.length) };
  if (query.length !== 2 || typeof field !== 'string') return;
  const join = field.toUpperCase();
  if (join !== 'AND' && join !== 'OR' && join !== 'NOT') return;
  const list = join === 'NOT' ? [op] : op;
  if (!Array.isArray(list) || !list.length) return;
  const items: Group['items'] = [];
  for (const item of list) {
    const part = partOf(item, items.length);
    if (!part) return;
    items.push(part);
  }
  return { key, join, items };
}

/** The limits on adding conditions do not cut down an existing view. */
export function readGroup(text: string): Group | undefined {
  if (!text) return blank();
  try {
    const part = partOf(JSON.parse(text), 0);
    if (part) return 'join' in part ? part : { key: 0, join: 'OR', items: [part] };
  } catch {
    // An invalid address can still be edited as text or removed.
  }
  return;
}

function encode(part: Group | Line): unknown[] | undefined {
  if ('join' in part) {
    if (!part.items.length) return;
    const items = part.items.map(encode);
    if (items.includes(undefined)) return;
    if (part.join === 'NOT') return items.length === 1 ? ['NOT', items[0]] : undefined;
    return [part.join, items];
  }
  const { field, op, value } = part;
  if (field === null || !op || value == null || part.title) return;
  if (!part.keptEmpty && (value === '' || (Array.isArray(value) ? !value.length : typeof value === 'object')))
    return;
  return [field, op, value];
}

/** Empty removes the filter. Undefined leaves the last complete query in place. */
export function writeGroup(group: Group): string | undefined {
  if (!group.items.length) return '';
  const query = encode(group);
  return query ? JSON.stringify(query) : undefined;
}

/** Rules 38 and 39 can coexist with rule 42. A change replaces only the rules shown. */
export function fieldFilters(filters: Filters) {
  const names: string[] = [];
  const parts: string[] = [];
  for (const [name, join] of [
    ['custom_fields__id__all', 'AND'],
    ['custom_fields__id__in', 'OR'],
  ] as const) {
    const ids = filters[name]?.split(',').map((word) => word.trim());
    if (!ids?.every((id) => /^\d+$/.test(id) && Number.isSafeInteger(Number(id)))) continue;
    names.push(name);
    parts.push(JSON.stringify([join, ids.map((id) => [Number(id), 'exists', true])]));
  }
  if (filters.custom_field_query) {
    // Keep an invalid query separate from the other rules, even if it looks like two conditions.
    if (parts.length && !readGroup(filters.custom_field_query))
      return { names: ['custom_field_query'], query: filters.custom_field_query };
    names.push('custom_field_query');
    parts.push(filters.custom_field_query);
  }
  const query = parts.length > 1 ? `["AND",[${parts.join(',')}]]` : (parts[0] ?? '');
  return { names, query };
}

export const units = ['days', 'weeks', 'months', 'years'] as const;
export function optionFor<T extends { id: string; label: string }>(
  options: readonly T[],
  value: unknown,
): T | undefined {
  return options.find((option) => option.id === value) ?? options.find((option) => option.label === value);
}
export type Unit = (typeof units)[number];
export interface Offset {
  direction: 'past' | 'future';
  count: number;
  unit: Unit;
}

export function relative(date: string): Offset | undefined {
  const [, future, count, each, past] = /^(in )?(\d+) (day|week|month|year)s?( ago)?$/.exec(date) ?? [];
  if (!each || !!future === !!past || !Number.isSafeInteger(Number(count))) return;
  return { direction: future ? 'future' : 'past', count: Number(count), unit: `${each}s` as Unit };
}

export function relativeDay({ direction, count, unit }: Offset): string {
  const interval = `${count} ${count === 1 ? unit.slice(0, -1) : unit}`;
  return direction === 'past' ? `${interval} ago` : `in ${interval}`;
}

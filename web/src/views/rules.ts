/**
 * The rules of a saved view, and the filters of the document list that mean the same (#102). A rule that the user
 * has not touched stays as it is, also if the list cannot use it.
 */

import { documentParameters } from '../api/parameters.ts';
import type { components } from '../api/schema.ts';
import { sameQuery } from '../documents/filters/query.ts';
import type { Filters } from '../documents/list-address.ts';

export type Rule = components['schemas']['SavedViewFilterRule'];

/** The parameter of the list for each number of a rule. The position is the number. */
const parameters = [
  'title_search',
  'content__icontains',
  'archive_serial_number',
  'correspondent__id',
  'document_type__id',
  'is_in_inbox',
  'tags__id__all',
  'is_tagged',
  'created__date__lt',
  'created__date__gt',
  'created__year',
  'created__month',
  'created__day',
  'added__date__lt',
  'added__date__gt',
  'modified__date__lt',
  'modified__date__gt',
  'tags__id__none',
  'archive_serial_number__isnull',
  'text',
  'query',
  'more_like_id',
  'tags__id__in',
  'archive_serial_number__gt',
  'archive_serial_number__lt',
  'storage_path__id',
  'correspondent__id__in',
  'correspondent__id__none',
  'document_type__id__in',
  'document_type__id__none',
  'storage_path__id__in',
  'storage_path__id__none',
  'owner__id',
  'owner__id__in',
  'owner__isnull',
  'owner__id__none',
  'custom_fields__icontains',
  'shared_by__id',
  'custom_fields__id__all',
  'custom_fields__id__in',
  'custom_fields__id__none',
  'has_custom_fields',
  'custom_field_query',
  'created__date__lte',
  'created__date__gte',
  'added__date__lte',
  'added__date__gte',
  'mime_type',
  'title_search',
  'text',
  'has_duplicates',
] as const;

/** The name of the parameter of a rule, for a rule that the list cannot use. */
export const parameterOf = ({ rule_type }: Rule): string | undefined => parameters[rule_type];

/** These rules leave the day itself out. New clients write the day beside it, with another number. */
const olderDays: Readonly<Record<number, { type: number; days: 1 | -1 }>> = {
  8: { type: 43, days: -1 },
  9: { type: 44, days: 1 },
  13: { type: 45, days: -1 },
  14: { type: 46, days: 1 },
};

/** Without a value, or with -1, these rules ask whether a document has a value at all. */
const canBeEmpty = [3, 4, 25];
const anyValue = '-1';
const emptyOf = (type: number) => `${parameters[type]}`.replace(/__id$/, '__isnull');

/** The longest value that a rule can have. */
const longestValue = 255;

const isList = (name: string) => name === 'shared_by__id' || /__id__(in|all|none)$/.test(name);
const idsIn = (value: string) => value.split(',').map((id) => String(Number(id)));

/** Another day, or nothing if the calendar has no such day. */
function besideDay(date: string, days: number): string | undefined {
  const day = new Date(`${date}T00:00:00Z`);
  if (!/^\d{4}-\d\d-\d\d$/.test(date) || Number.isNaN(day.getTime())) return undefined;
  // JavaScript makes the first of March of a 30th of February.
  if (day.toISOString().slice(0, 10) !== date) return undefined;
  day.setUTCDate(day.getUTCDate() + days);
  const next = day.toISOString().slice(0, 10);
  return /^\d{4}-/.test(next) ? next : undefined;
}

/** Whether this is a query for custom fields. Only the server knows whether the fields exist. */
function isQuery(query: unknown): boolean {
  if (!Array.isArray(query)) return false;
  if (query.length === 3)
    return ['string', 'number'].includes(typeof query[0]) && typeof query[1] === 'string';
  const [word, value] = query;
  if (query.length !== 2 || typeof word !== 'string') return false;
  if (/^not$/i.test(word)) return isQuery(value);
  return /^(and|or)$/i.test(word) && Array.isArray(value) && value.length > 0 && value.every(isQuery);
}

function isQueryText(text: string): boolean {
  try {
    return isQuery(JSON.parse(text));
  } catch {
    return false;
  }
}

/** The value that the list takes, or nothing. The list would refuse all documents because of one wrong value. */
function usable(name: string, value: string): string | undefined {
  if (name === 'custom_field_query') return isQueryText(value) ? value : undefined;
  switch (documentParameters[name]) {
    case 'boolean':
      return { 1: 'true', true: 'true', 0: 'false', false: 'false' }[value.toLowerCase()];
    case 'integer':
      return /^-?\d{1,15}$/.test(value) ? String(Number(value)) : undefined;
    case 'date':
      return besideDay(value, 0);
    case 'string':
      return !isList(name) || /^\d{1,15}(\s*,\s*\d{1,15})*$/.test(value) ? value : undefined;
    default:
      return undefined;
  }
}

type Filter = readonly [name: string, value: string];

/** One rule as a filter. An empty value filters nothing. */
function filterOf({ rule_type, value }: Rule): Filter | 'idle' | 'unusable' {
  const name = parameters[rule_type];
  if (name === undefined) return 'unusable';
  if (canBeEmpty.includes(rule_type) && (value === null || value === anyValue))
    return [emptyOf(rule_type), String(value === null)];
  const text = value?.trim() ?? '';
  // For the page of v3.6.3, everything else means "no", also a rule without a value.
  if (documentParameters[name] === 'boolean') return [name, String(text === 'true' || text === '1')];
  if (!text) return 'idle';
  const older = olderDays[rule_type];
  const filter = older ? ([parameters[older.type], besideDay(text, older.days)] as const) : [name, text];
  const sent = filter[1] === undefined ? undefined : usable(filter[0] as string, filter[1]);
  return sent === undefined ? 'unusable' : [filter[0] as string, sent];
}

/** Two filters of one name that must both be true. Without a result, one filter cannot say it. */
function both(name: string, one: string, other: string): string | undefined {
  if (one === other) return one;
  if (/__(all|none)$/.test(name)) return [...new Set([...idsIn(one), ...idsIn(other)])].join(',');
  if (/__in$/.test(name))
    return (
      idsIn(one)
        .filter((id) => idsIn(other).includes(id))
        .join(',') || undefined
    );
  // The later day is the stricter one for "from", and the earlier one for "until". The texts have the same length.
  if (/__date__gte$/.test(name)) return one > other ? one : other;
  if (/__date__lte$/.test(name)) return one < other ? one : other;
  if (/_number__gt$/.test(name)) return String(Math.max(Number(one), Number(other)));
  if (/_number__lt$/.test(name)) return String(Math.min(Number(one), Number(other)));
  // Each of the words must be there, so more words are one search.
  if (name === 'text' || name === 'title_search') return `${one} ${other}`;
  return undefined;
}

/** What a view means for the list. All numbers are positions in the rules. */
interface Reading {
  filters: Filters;
  /** The rules that a filter comes from. */
  sources: ReadonlyMap<string, readonly number[]>;
  /** The list cannot use them, so it may show more documents than the view means. */
  unusable: readonly number[];
}

export function readRules(rules: readonly Rule[]): Reading {
  const found = new Map<string, { value: string; from: number[] }>();
  const unusable: number[] = [];
  const add = (name: string, value: string, from: number[]) => {
    const other = found.get(name);
    const value2 = other ? both(name, other.value, value) : value;
    if (value2 === undefined) return void unusable.push(...from);
    found.set(name, { value: value2, from: [...(other?.from ?? []), ...from] });
  };
  for (const type of new Set(rules.map(({ rule_type }) => rule_type))) {
    const all = rules.flatMap((rule, index) => (rule.rule_type === type ? [index] : []));
    const name = parameters[type];
    if (name && isList(name)) {
      const parts = all.map((index) => [index, filterOf(rules[index] as Rule)] as const);
      unusable.push(...parts.flatMap(([index, part]) => (part === 'unusable' ? [index] : [])));
      const good = parts.flatMap(([index, part]) =>
        typeof part === 'string' ? [] : [[index, part[1]] as const],
      );
      if (good.length)
        add(
          name,
          good.map(([, value]) => value).join(','),
          good.map(([index]) => index),
        );
      continue;
    }
    // A view has at most one rule of all other types. If it has more, the last one counts.
    const filter = filterOf(rules[all.at(-1) as number] as Rule);
    if (filter === 'unusable') unusable.push(...all);
    else if (filter !== 'idle') add(...filter, all);
  }
  // The list takes one of the two searches at once.
  const title = found.get('title_search');
  if (title && found.has('text')) {
    unusable.push(...title.from);
    found.delete('title_search');
  }
  return {
    filters: Object.fromEntries([...found].map(([name, { value }]) => [name, value])),
    sources: new Map([...found].map(([name, { from }]) => [name, from])),
    unusable: unusable.sort((one, other) => one - other),
  };
}

/** The numbers that new rules get. */
const types: Readonly<Record<string, number>> = {
  title_search: 48,
  text: 49,
  query: 20,
  mime_type: 47,
  content__icontains: 1,
  custom_fields__icontains: 36,
  archive_serial_number: 2,
  archive_serial_number__isnull: 18,
  archive_serial_number__gt: 23,
  archive_serial_number__lt: 24,
  correspondent__id: 3,
  document_type__id: 4,
  storage_path__id: 25,
  owner__id: 32,
  correspondent__isnull: 3,
  correspondent__id__in: 26,
  correspondent__id__none: 27,
  document_type__isnull: 4,
  document_type__id__in: 28,
  document_type__id__none: 29,
  storage_path__isnull: 25,
  storage_path__id__in: 30,
  storage_path__id__none: 31,
  owner__isnull: 34,
  owner__id__in: 33,
  owner__id__none: 35,
  shared_by__id: 37,
  tags__id__all: 6,
  tags__id__in: 22,
  tags__id__none: 17,
  is_tagged: 7,
  is_in_inbox: 5,
  has_duplicates: 50,
  has_custom_fields: 41,
  custom_fields__id__all: 38,
  custom_fields__id__in: 39,
  custom_fields__id__none: 40,
  custom_field_query: 42,
  created__year: 10,
  created__month: 11,
  created__day: 12,
  created__date__lte: 43,
  created__date__gte: 44,
  added__date__lte: 45,
  added__date__gte: 46,
  modified__date__lte: 15,
  modified__date__gte: 16,
};

/** Rules 15 and 16 leave the day itself out, and there are no newer ones. */
const outside: Readonly<Record<string, 1 | -1>> = { modified__date__lte: 1, modified__date__gte: -1 };

/** The same filter with the name that a rule can have, so that two ways to say one thing are equal. */
function usual([name, value]: Filter, filters: Filters): Filter | undefined {
  const [, field, test] = /^(created|added|modified)(?:__date)?__([gl]te?)$/.exec(name) ?? [];
  // `added` and `modified` have a time, and only `__date` compares days.
  if (field && test && documentParameters[name] === 'date') {
    const day = besideDay(value, { gt: 1, lt: -1 }[test] ?? 0);
    return day === undefined ? undefined : [`${field}__date__${test.slice(0, 1)}te`, day];
  }
  if (name === 'archive_serial_number__gte') return ['archive_serial_number__gt', String(Number(value) - 1)];
  if (name === 'archive_serial_number__lte') return ['archive_serial_number__lt', String(Number(value) + 1)];
  if (name === 'tags__id' || (name === 'tags__id__in' && new Set(idsIn(value)).size === 1))
    return ['tags__id__all', value];
  if (/^(correspondent|document_type|storage_path|owner)__id$/.test(name)) {
    const list = `${name}__in`;
    // A disjoint pair means no documents. Keep both tests, since no single list can express that.
    if (filters[list] && !idsIn(filters[list]).includes(value)) return [name, value];
    return [list, value];
  }
  return Object.hasOwn(types, name) ? [name, value] : undefined;
}

function sorted(name: string, value: string): string {
  if (name === 'query') return sameQuery(value);
  if (!isList(name)) return value.trim();
  return [...new Set(idsIn(value))].sort((one, other) => Number(one) - Number(other)).join(',');
}

/** What the filters mean, and the ones that no rule can say. */
function meaningOf(filters: Filters) {
  /** For a comparison, so the order of a list does not count here. */
  const meaning = new Map<string, string>();
  const values = new Map<string, string>();
  const keys = new Map<string, string>();
  const impossible: string[] = [];
  for (const filter of Object.entries(filters)) {
    // An address can have a value that the list refuses. No view may keep that.
    const [key, value] = (usable(...filter) !== undefined && usual(filter, filters)) || [];
    const other = key === undefined ? undefined : values.get(key);
    const together =
      key === undefined || value === undefined
        ? undefined
        : other === undefined
          ? value
          : both(key, other, value);
    const [first] = key === undefined || together === undefined ? [] : rulesFor(key, together);
    if (key === undefined || together === undefined || (first?.value?.length ?? 0) > longestValue) {
      impossible.push(filter[0]);
      continue;
    }
    values.set(key, together);
    meaning.set(key, sorted(key, together));
    keys.set(filter[0], key);
  }
  return { meaning, values, keys, impossible };
}

function rulesFor(key: string, value: string): Rule[] {
  const rule_type = types[key] as number;
  if (isList(key)) return [...new Set(idsIn(value))].map((id) => ({ rule_type, value: id }));
  if (canBeEmpty.includes(rule_type) && key.endsWith('__isnull'))
    return [{ rule_type, value: value === 'true' ? null : anyValue }];
  const days = outside[key];
  return [{ rule_type, value: days ? (besideDay(value, days) ?? value) : value }];
}

/** The filters that a view cannot keep, by the names of their parameters. */
export const withoutRule = (filters: Filters): string[] => meaningOf(filters).impossible;

/** Whether two filters show the same documents, also if they say it in different ways. */
export function areSame(one: Filters, other: Filters): boolean {
  const texts = [one, other].map((filters) => {
    const { meaning, impossible } = meaningOf(filters);
    const rest = impossible.map((name) => [name, filters[name] ?? '']);
    return JSON.stringify([...meaning, ...rest].sort(([a], [b]) => ((a as string) < (b as string) ? -1 : 1)));
  });
  return texts[0] === texts[1];
}

/**
 * A rule in the form of new clients. Only the older ones for days change. If the view also has the newer rule, both
 * count, and two rules with one number would not: then the last one covers the other.
 */
function renewed(rule: Rule, saved: readonly Rule[]): Rule {
  const older = olderDays[rule.rule_type];
  if (!older || saved.some(({ rule_type }) => rule_type === older.type)) return rule;
  const day = besideDay(rule.value?.trim() ?? '', older.days);
  return day ? { rule_type: older.type, value: day } : rule;
}

interface Written {
  rules: Rule[];
  /**
   * The positions of the rules that go away although nobody has taken them out. The list could not use them, and
   * without the rule beside them they would begin to filter, for example the first of two searches.
   */
  leaving: number[];
}

function write(filters: Filters, saved: readonly Rule[], removed: readonly number[]): Written {
  const { filters: old, sources } = readRules(saved);
  const [before, now] = [meaningOf(old), meaningOf(filters)];
  /** The key of each rule that has made a filter. */
  const keys = new Map<number, string>();
  for (const [name, from] of sources)
    for (const index of from) keys.set(index, before.keys.get(name) ?? name);
  const written = new Set<string>();
  const newRules = (key: string): Rule[] => {
    const value = now.values.get(key);
    if (value === undefined || written.has(key)) return [];
    written.add(key);
    return rulesFor(key, value);
  };
  /** The rules that no filter shows, so nobody has decided about them, with their positions. */
  const untouched = new Map<Rule, number>();
  const kept = saved.flatMap((rule, index) => {
    const key = keys.get(index);
    if (key === undefined) {
      if (removed.includes(index)) return [];
      const copy = { ...rule };
      untouched.set(copy, index);
      return [copy];
    }
    if (before.meaning.get(key) !== now.meaning.get(key)) return newRules(key);
    written.add(key);
    return [renewed(rule, saved)];
  });
  const rules = [...kept, ...[...now.meaning.keys()].flatMap(newRules)];
  const { sources: next } = readRules(rules);
  const filtering = new Set([...next].flatMap(([, from]) => from).map((index) => rules[index] as Rule));
  const isLeaving = (rule: Rule) => untouched.has(rule) && filtering.has(rule);
  return {
    rules: rules.filter((rule) => !isLeaving(rule)),
    leaving: rules.filter(isLeaving).map((rule) => untouched.get(rule) as number),
  };
}

/**
 * The rules for these filters. What still means the same as in the saved view keeps its rules and their places.
 * `removed` has the positions of the rules that the list cannot use and that the user does not want any more.
 */
export const writeRules = (
  filters: Filters,
  saved: readonly Rule[] = [],
  removed: readonly number[] = [],
): Rule[] => write(filters, saved, removed).rules;

/** The positions of the rules that the user has not taken out and that go away with a save all the same. */
export const leavingRules = (
  filters: Filters,
  saved: readonly Rule[],
  removed: readonly number[],
): number[] => write(filters, saved, removed).leaving;

/**
 * What the menus of the filter bar mean, and how it stands in the address
 * (#54). Every function here reads or writes parameters only, so the address
 * is the one place that knows the filter.
 */

import { documentParameters } from '../../api/parameters.ts';
import type { Filters } from '../list-address.ts';

/** A part of a filter, and the parameters that it comes from. All other parameters are shown on their own. */
export interface Read<Choice> {
  choice: Choice;
  names: string[];
  /** A conjunction that has to be shown separately. A new menu choice replaces both parts. */
  replaced?: string[];
}

const ids = (value: string | undefined): number[] =>
  (value ?? '').split(',').flatMap((part) => (/^\s*\d+\s*$/.test(part) ? [Number(part)] : []));

const present = (filters: Filters, names: string[]) => names.filter((name) => name in filters);

/** Some or none of the correspondents, document types, storage paths or owners. */
export interface OneOf {
  ids: number[];
  /** The entry for documents without a value. It excludes all others. */
  isEmpty: boolean;
  /** Turns the choice around: none of these, or with any value. */
  isNegated: boolean;
}

export type OneOfField = 'correspondent' | 'document_type' | 'storage_path' | 'owner';

export function readOneOf(filters: Filters, field: OneOfField): Read<OneOf> {
  const nothing = { ids: [], isEmpty: false, isNegated: false };
  const names = present(filters, [`${field}__id__in`, `${field}__id`]);
  if (names.length > 1) return { choice: nothing, names: [], replaced: names };
  if (names[0]) return { choice: { ...nothing, ids: ids(filters[names[0]]) }, names };
  const none = `${field}__id__none`;
  if (none in filters)
    return { choice: { ids: ids(filters[none]), isEmpty: false, isNegated: true }, names: [none] };
  const empty = `${field}__isnull`;
  if (empty in filters)
    return { choice: { ids: [], isEmpty: true, isNegated: filters[empty] === 'false' }, names: [empty] };
  return { choice: nothing, names: [] };
}

export function writeOneOf(field: OneOfField, { ids, isEmpty, isNegated }: OneOf): Filters {
  if (isEmpty) return { [`${field}__isnull`]: isNegated ? '0' : '1' };
  if (!ids.length) return {};
  return { [`${field}__id__${isNegated ? 'none' : 'in'}`]: ids.join(',') };
}

/** Null stands for the entry of documents without a value. */
export function toggleOneOf(choice: OneOf, id: number | null): OneOf {
  if (id === null) return { ids: [], isEmpty: !choice.isEmpty, isNegated: false };
  const others = choice.ids.filter((one) => one !== id);
  const next = others.length < choice.ids.length ? others : [...choice.ids, id];
  return { ids: next, isEmpty: false, isNegated: choice.isNegated && !choice.isEmpty && next.length > 0 };
}

export interface TagChoice {
  chosen: number[];
  excluded: number[];
  /** With "any", one of the chosen tags is enough. */
  mode: 'all' | 'any';
  /** Only documents without a tag. It excludes all others. */
  isEmpty: boolean;
}

export const noTags: TagChoice = { chosen: [], excluded: [], mode: 'all', isEmpty: false };

export function readTags(filters: Filters): Read<TagChoice> {
  if (filters.is_tagged === 'false') return { choice: { ...noTags, isEmpty: true }, names: ['is_tagged'] };
  const [name] = present(filters, ['tags__id__all', 'tags__id__in', 'tags__id']);
  return {
    choice: {
      chosen: name ? ids(filters[name]) : [],
      excluded: ids(filters.tags__id__none),
      mode: name === 'tags__id__in' ? 'any' : 'all',
      isEmpty: false,
    },
    names: [...(name ? [name] : []), ...present(filters, ['tags__id__none'])],
  };
}

export function writeTags({ chosen, excluded, mode, isEmpty }: TagChoice): Filters {
  if (isEmpty) return { is_tagged: '0' };
  return {
    ...(chosen.length && { [mode === 'any' ? 'tags__id__in' : 'tags__id__all']: chosen.join(',') }),
    ...(excluded.length && { tags__id__none: excluded.join(',') }),
  };
}

export type TagState = 'chosen' | 'excluded' | 'free';

export function tagState({ chosen, excluded }: TagChoice, id: number): TagState {
  if (chosen.includes(id)) return 'chosen';
  return excluded.includes(id) ? 'excluded' : 'free';
}

/** Goes from free to chosen, to excluded, and to free. `below` has all tags below this one. */
export function toggleTag(choice: TagChoice, id: number | null, below: number[] = []): TagChoice {
  if (id === null) return { ...noTags, isEmpty: !choice.isEmpty };
  const state = tagState(choice, id);
  const without = (list: number[], gone: number[]) => list.filter((one) => !gone.includes(one));
  if (state === 'free') return { ...choice, isEmpty: false, chosen: [...choice.chosen, id] };
  // A document with a tag has all tags above it. So a child makes no sense without its parent.
  const gone = [id, ...below];
  const next = { ...choice, chosen: without(choice.chosen, gone) };
  if (state === 'chosen') return { ...next, excluded: [...choice.excluded, id] };
  return { ...next, excluded: without(choice.excluded, gone) };
}

/** A click on a tag in the list: only this tag more, or without it again. */
export function clickTag(choice: TagChoice, id: number, below: number[] = []): TagChoice {
  if (tagState(choice, id) !== 'chosen')
    return {
      ...choice,
      isEmpty: false,
      excluded: choice.excluded.filter((one) => one !== id),
      chosen: [...choice.chosen, id],
    };
  return { ...choice, chosen: choice.chosen.filter((one) => one !== id && !below.includes(one)) };
}

/** What the text field searches in. */
export type TextMode = 'text' | 'title' | 'serial' | 'type' | 'query' | 'duplicates' | 'similar';

/** `empty` and `any` need no number. */
export type SerialTest = 'is' | 'empty' | 'any' | 'above' | 'below';

export interface TextChoice {
  mode: TextMode;
  value: string;
  test: SerialTest;
}

/** The names of older addresses come second. They search for the whole text, and not for each word. */
const textNames: Record<'text' | 'title' | 'type' | 'query' | 'similar', string[]> = {
  text: ['text', 'title_content'],
  title: ['title_search', 'title__icontains'],
  query: ['query'],
  type: ['mime_type'],
  similar: ['more_like_id'],
};

const serialNames: Record<Exclude<SerialTest, 'empty' | 'any'>, string> = {
  is: 'archive_serial_number',
  above: 'archive_serial_number__gt',
  below: 'archive_serial_number__lt',
};

const isRefused = (name: string) => documentParameters[name] === 'refused';

/** Whether the server has a search of this kind. */
export const hasMode = (mode: TextMode): boolean =>
  !(mode in textNames) || !textNames[mode as keyof typeof textNames].every(isRefused);

/** One parameter of the address belongs to the text field. Undefined means that there is none. */
export function readText(filters: Filters): Read<TextChoice> | undefined {
  for (const [mode, names] of Object.entries(textNames) as [keyof typeof textNames, string[]][]) {
    const [name] = present(filters, names);
    if (name) return { choice: { mode, value: filters[name] ?? '', test: 'is' }, names: [name] };
  }
  for (const [test, name] of Object.entries(serialNames) as [keyof typeof serialNames, string][]) {
    if (name in filters)
      return { choice: { mode: 'serial', value: filters[name] ?? '', test }, names: [name] };
  }
  const { archive_serial_number__isnull: isEmpty, has_duplicates: hasDuplicates } = filters;
  if (isEmpty)
    return {
      choice: { mode: 'serial', value: '', test: isEmpty === 'true' ? 'empty' : 'any' },
      names: ['archive_serial_number__isnull'],
    };
  if (hasDuplicates)
    return { choice: { mode: 'duplicates', value: hasDuplicates, test: 'is' }, names: ['has_duplicates'] };
  return undefined;
}

export function writeText({ mode, value, test }: TextChoice): Filters {
  if (mode === 'serial' && (test === 'empty' || test === 'any'))
    return { archive_serial_number__isnull: test === 'empty' ? '1' : '0' };
  const text = value.trim();
  if (!text) return {};
  if (mode === 'serial') return { [serialNames[test as keyof typeof serialNames]]: text };
  if (mode === 'duplicates') return { has_duplicates: text === 'true' ? '1' : '0' };
  const names = textNames[mode];
  return { [names.find((name) => !isRefused(name)) ?? (names[0] as string)]: text };
}

/** Whether the text field may send this value now, while the user is typing. */
export function isReady({ mode, value }: TextChoice): boolean {
  const { length } = value.trim();
  return length === 0 || length >= (['text', 'title', 'type'].includes(mode) ? 3 : 1);
}

/** The words to mark in a document that was found with these filters. */
export function wordsToMark(filters: Filters): string[] {
  const read = readText(filters)?.choice;
  if (read?.mode === 'text') return read.value.split(/\s+/).filter((word) => word.length > 1);
  if (read?.mode !== 'query') return [];
  // The words of a query without its operators, fields and ranges.
  return read.value
    .replace(/\b[\w.]+:(\[[^\]]*\]|"[^"]*"|\S+)/g, ' ')
    .split(/[^\p{L}\p{N}]+/u)
    .filter((word) => word.length > 1 && !['AND', 'OR', 'NOT', 'TO'].includes(word));
}

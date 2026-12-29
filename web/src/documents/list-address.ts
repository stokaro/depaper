/** The order, the page and the filters of the document list, as they stand in the address (#53, #54). */

import { documentParameters } from '../api/parameters.ts';
import { type CustomKey, isCustomKey } from './custom-fields.ts';
import { restOf } from './filters/query.ts';

/** The values of `sort`, beside the custom fields. The names are the ones of the API. */
export const orderFields = [
  'title',
  'created',
  'added',
  'modified',
  'correspondent__name',
  'document_type__name',
  'storage_path__name',
  'archive_serial_number',
  'page_count',
  'num_notes',
  'owner',
  'score',
] as const;

export type OrderField = (typeof orderFields)[number] | CustomKey;

/** The server refuses the list if a custom field does not exist any more. */
export const isOrderField = (name: string): name is OrderField =>
  isCustomKey(name) || orderFields.some((field) => field === name);

export interface Order {
  field: OrderField;
  descending: boolean;
}

/** The names and values of the filters that go to the server. */
export type Filters = Readonly<Record<string, string>>;

/** Leave any previous search and its page behind. */
export const similarAddress = (id: number) => `/documents?more_like_id=${id}`;

/** A search in the words of the documents gives each result a relevance. */
const searches = ['text', 'title_search', 'query', 'more_like_id'];

/** Whether the query has only periods, such as `created:"this month"`. All documents fit them equally well. */
const hasOnlyPeriods = ({ query }: Filters): boolean => query !== undefined && !restOf(query).trim();

export const hasRelevance = (filters: Filters): boolean =>
  searches.some((name) => name in filters && !(name === 'query' && hasOnlyPeriods(filters)));

/** The order that the address names. Without one, the server decides: the newest or the best match first. */
export function orderFrom(address: URLSearchParams): Order | undefined {
  const field = address.get('sort') ?? '';
  if (!isOrderField(field) || (field === 'score' && !hasRelevance(filtersFrom(address)))) return undefined;
  return { field, descending: address.get('reverse') === '1' };
}

/** The order in the form of the API. */
export const orderText = ({ field, descending }: Order): string => `${descending ? '-' : ''}${field}`;

/**
 * What a request for the list says about the order. The server sorts by relevance as soon as there is a query. So
 * for one that has only periods, the request itself asks for the newest first.
 */
export function orderingOf(filters: Filters, order: Order | undefined): string | undefined {
  if (order) return orderText(order);
  const isPlain = hasOnlyPeriods(filters) && !hasRelevance(filters);
  return isPlain ? orderText(orderOfServer(filters)) : undefined;
}

/** What the list shows without an order in the address. */
export const orderOfServer = (filters: Filters): Order => ({
  field: hasRelevance(filters) ? 'score' : 'created',
  descending: true,
});

/**
 * The filters that say exactly which documents the list has. A search in the order of the relevance leaves the
 * weak documents out, and every other order shows them. So for these, one order stands for all.
 */
export const membersOf = (filters: Filters, order: Order | undefined): Filters => {
  const isWhole = hasRelevance(filters) ? order && order.field !== 'score' : hasOnlyPeriods(filters);
  return isWhole ? { ...filters, ordering: '-created' } : filters;
};

/** Writes the order into the address and leaves the filters alone. */
export function withOrder(address: URLSearchParams, order: Order | undefined): URLSearchParams {
  const next = new URLSearchParams(address);
  for (const name of ['sort', 'reverse', 'page']) next.delete(name);
  if (order) next.set('sort', order.field);
  if (order?.descending) next.set('reverse', '1');
  return next;
}

export function pageFrom(address: URLSearchParams): number {
  const page = address.get('page') ?? '';
  return /^[1-9]\d{0,8}$/.test(page) ? Number(page) : 1;
}

export function withPage(address: URLSearchParams, page: number): URLSearchParams {
  const next = new URLSearchParams(address);
  if (page > 1) next.set('page', String(page));
  else next.delete('page');
  return next;
}

/** Parameters of the address that belong to the interface. The ones from `view` on are only for saved views. */
const own = ['sort', 'reverse', 'page', 'view', 'changed', 'form', 'columns', 'without'];

/** Parameters of the API that change the form of the answer. An address must not set them. */
const forms = [
  'page',
  'page_size',
  'ordering',
  'fields',
  'full_perms',
  'truncate_content',
  'include_selection_data',
  'user_access',
];

/** The server takes these lists only if every part is a number. Otherwise it leaves the filter out. */
const isIdList = (name: string) => /^(tags|custom_fields)__id__(in|all|none)$|__id__none$/.test(name);

/**
 * The value that the API gets, or undefined if the filter would have no
 * effect. The list must not look filtered then.
 */
function sentValue(name: string, value: string): string | undefined {
  if (!Object.hasOwn(documentParameters, name) || forms.includes(name) || !value) return undefined;
  if (documentParameters[name] === 'boolean') {
    // The reference writes 1 and 0. One filter of the API takes only the words.
    return { 1: 'true', true: 'true', 0: 'false', false: 'false' }[value.toLowerCase()];
  }
  return isIdList(name) && !/^[\s\d,]*\d[\s\d,]*$/.test(value) ? undefined : value;
}

/** A filter in the address has the name that the API takes, for example `tags__id__all=3`. */
export function filtersFrom(address: URLSearchParams): Filters {
  return Object.fromEntries(
    [...address].flatMap(([name, value]) => {
      const sent = sentValue(name, value);
      return sent === undefined ? [] : [[name, sent]];
    }),
  );
}

/**
 * What looks like a filter in the address, but does nothing. The page must say so: `unknown` has names, and
 * `wrong` has the filters with a value that the server would leave out.
 */
export function unusedFilters(address: URLSearchParams): { unknown: string[]; wrong: string[] } {
  const used = filtersFrom(address);
  const unused = [...address].filter(([name, value]) => value && !own.includes(name) && !(name in used));
  const isKnown = (name: string) => Object.hasOwn(documentParameters, name) && !forms.includes(name);
  return {
    unknown: [...new Set(unused.flatMap(([name]) => (isKnown(name) ? [] : [name])))],
    wrong: unused.flatMap(([name, value]) => (isKnown(name) ? [`${name} = ${value}`] : [])),
  };
}

/** Takes filters away and sets others. The page starts again at the first one. */
export function withFilters(
  address: URLSearchParams,
  removed: Iterable<string>,
  set: Filters = {},
): URLSearchParams {
  const next = new URLSearchParams(address);
  for (const name of [...removed, 'page']) next.delete(name);
  for (const [name, value] of Object.entries(set)) next.set(name, value);
  return next;
}

/** Keeps only what is no filter. Names that do nothing go away too. */
export function withoutFilters(address: URLSearchParams): URLSearchParams {
  return new URLSearchParams([...address].filter(([name]) => own.includes(name) && name !== 'page'));
}

/** The query of an address with its question mark. The commas stay readable. */
export const searchText = (address: URLSearchParams): string => {
  const text = address.toString().replaceAll('%2C', ',');
  return text && `?${text}`;
};

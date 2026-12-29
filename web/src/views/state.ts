/**
 * What the page of a saved view shows. `/view/5` is the saved state. After a change, the whole state stands in the
 * address: the filters, the order, the form, the columns, and which rules without a filter are taken out. So the
 * back button and a reload need nothing else.
 */

import type { components } from '../api/schema.ts';
import { type CustomKey, isCustomKey } from '../documents/custom-fields.ts';
import { type Display, type FieldId, type Form, fieldIds, forms } from '../documents/display.ts';
import {
  type Filters,
  filtersFrom,
  isOrderField,
  type Order,
  orderFrom,
  orderOfServer,
  searchText,
  withFilters,
} from '../documents/list-address.ts';
import { areSame, type Rule, readRules, writeRules } from './rules.ts';

export type View = components['schemas']['SavedView'];
/** The parts that a save of the list writes. The name, the picture and the access stay. */
export type ViewParts = Pick<
  View,
  'filter_rules' | 'sort_field' | 'sort_reverse' | 'display_mode' | 'display_fields'
>;

/** The body of a request. A newer server can have more numbers for rules than this interface knows. */
export const bodyOf = (parts: ViewParts) =>
  parts as Pick<components['schemas']['SavedViewRequest'], keyof ViewParts>;

/** What a view shows that says nothing about it. */
const usualForm: Form = 'smallCards';
const usualColumns: readonly string[] = fieldIds.filter((id) => id !== 'added');

const listIn = (value: string | null) => (value ? value.split(',') : []);

/** The state of the view in the form of a list address, as the server has it. */
export function savedAddress(
  view: Pick<View, 'id' | 'filter_rules' | 'sort_field' | 'sort_reverse'> &
    Partial<Pick<View, 'display_mode' | 'display_fields'>>,
): URLSearchParams {
  const { id, filter_rules, sort_field, sort_reverse, display_mode, display_fields } = view;
  return new URLSearchParams({
    ...readRules(filter_rules).filters,
    ...(isOrderField(sort_field ?? '') && {
      sort: sort_field as string,
      ...(sort_reverse && { reverse: '1' }),
    }),
    ...(display_mode && { form: display_mode }),
    ...(display_fields?.length && { columns: display_fields.join() }),
    view: String(id),
  });
}

/**
 * The state that the page shows, from its address. The page itself always writes the whole state, together with
 * `changed`. In an address from somewhere else, each part takes the place of the same part of the saved view.
 */
export function shownAddress(search: URLSearchParams, view: View): URLSearchParams {
  const isWhole = search.has('changed');
  const shown = isWhole ? new URLSearchParams(search) : savedAddress(view);
  if (!isWhole) {
    // The direction belongs to the order, and the list takes one of the two searches at once.
    if (search.has('sort')) shown.delete('reverse');
    if (search.has('text')) shown.delete('title_search');
    if (search.has('title_search')) shown.delete('text');
    const words = ['text', 'title_search', 'query'];
    if (search.has('more_like_id')) for (const key of words) shown.delete(key);
    if (words.some((key) => search.has(key))) shown.delete('more_like_id');
    for (const [name, value] of search) shown.set(name, value);
  }
  shown.set('view', String(view.id));
  return shown;
}

const formIn = (address: URLSearchParams): Form =>
  forms.find((form) => form === address.get('form')) ?? usualForm;

const columnsIn = (address: URLSearchParams): readonly string[] => {
  const columns = listIn(address.get('columns'));
  return columns.length ? columns : usualColumns;
};

/** A short text that is another one for each other text. It is no secret, and nobody can gain from a wrong one. */
function digestOf(text: string): string {
  let [one, other] = [0xdeadbeef, 0x41c6ce57];
  for (const letter of text) {
    const code = letter.codePointAt(0) ?? 0;
    one = Math.imul(one ^ code, 2_654_435_761);
    other = Math.imul(other ^ code, 1_597_334_677);
  }
  return [one, other].map((part) => (part >>> 0).toString(36)).join('');
}

/** The saved state, for the question whether it is still the one that the user has begun with. */
export const stateOf = ({
  filter_rules,
  sort_field,
  sort_reverse,
  display_mode,
  display_fields,
}: ViewParts): string =>
  digestOf(
    JSON.stringify([
      filter_rules.map(({ rule_type, value }) => [rule_type, value]),
      sort_field,
      sort_reverse,
      display_mode,
      display_fields,
    ]),
  );

/** Somebody else can change the view meanwhile, so a rule is known by its content, and not by its place. */
const nameOf = ({ rule_type, value }: Rule) => digestOf(JSON.stringify([rule_type, value]));

/** The positions of the rules that the list cannot use and that the user has taken out. */
export function takenOut(address: URLSearchParams, { filter_rules }: Pick<View, 'filter_rules'>): number[] {
  const names = listIn(address.get('without'));
  return filter_rules.flatMap((rule, index) => (names.includes(nameOf(rule)) ? [index] : []));
}

/** The list without this rule of the view. */
export const withoutThisRule = (address: URLSearchParams, rule: Rule): URLSearchParams =>
  withFilters(address, ['without'], {
    without: [...listIn(address.get('without')), nameOf(rule)].join(),
  });

const isSameOrder = (one: Order | undefined, other: Order | undefined, filters: Filters) => {
  const [first, second] = [one, other].map((order) => order ?? orderOfServer(filters));
  return first?.field === second?.field && first?.descending === second?.descending;
};

const isSameSet = (one: readonly string[], other: readonly string[]) =>
  one.length === other.length && one.every((name) => other.includes(name));

function changesOf(address: URLSearchParams, view: View) {
  const saved = savedAddress(view);
  const filters = filtersFrom(address);
  return {
    filters: !areSame(filters, filtersFrom(saved)),
    order: !isSameOrder(orderFrom(address), orderFrom(saved), filters),
    form: formIn(address) !== formIn(saved),
    columns: !isSameSet(columnsIn(address), columnsIn(saved)),
    rules: takenOut(address, view).length > 0,
  };
}

/** Whether the page shows something else than the saved view. */
export const isChanged = (address: URLSearchParams, view: View): boolean =>
  Object.values(changesOf(address, view)).includes(true);

export const hasOtherFilters = (address: URLSearchParams, view: View): boolean => {
  const { filters, rules } = changesOf(address, view);
  return filters || rules;
};

/** The same list with the filters of the saved view. */
export const withSavedFilters = (address: URLSearchParams, view: View): URLSearchParams =>
  withFilters(address, [...Object.keys(filtersFrom(address)), 'without'], filtersFrom(savedAddress(view)));

/**
 * The state as the documents of the list remember it. In contrast to the address of the page, it also has the
 * filters of an unchanged view, so that nobody has to know the view to find the next document.
 */
export function listOf(address: URLSearchParams, view: View): string {
  const list = new URLSearchParams(address);
  list.set('view', String(view.id));
  if (!isChanged(address, view)) list.delete('changed');
  // This stays the state at the first change, also if the page hears of a newer one.
  else if (!list.has('changed')) list.set('changed', stateOf(view));
  return searchText(list);
}

/** What a save of the changed view sends. A part that the user has not changed goes back as it was. */
export function partsOf(address: URLSearchParams, view: View): ViewParts {
  const changes = changesOf(address, view);
  const filters = filtersFrom(address);
  const { field, descending } = orderFrom(address) ?? orderOfServer(filters);
  return {
    filter_rules: writeRules(filters, view.filter_rules, takenOut(address, view)),
    sort_field: changes.order ? field : view.sort_field,
    sort_reverse: changes.order ? descending : view.sort_reverse,
    display_mode: changes.form ? formIn(address) : view.display_mode,
    display_fields: changes.columns ? [...columnsIn(address)] : view.display_fields,
  };
}

/** The parts of a new view from the plain list. */
export function partsOfList(
  address: URLSearchParams,
  { form, visible }: { form: Form; visible: string[] },
): ViewParts {
  const filters = filtersFrom(address);
  const { field, descending } = orderFrom(address) ?? orderOfServer(filters);
  return {
    filter_rules: writeRules(filters),
    sort_field: field,
    sort_reverse: descending,
    display_mode: form,
    display_fields: visible,
  };
}

/** The form and the columns of a view, as the parts of the list want them. */
export function displayIn(address: URLSearchParams): Display {
  const columns = columnsIn(address);
  const own = fieldIds.map((id) => [id, columns.includes(id)] as const);
  const custom = columns.filter(isCustomKey).map((key) => [key, true] as const);
  return { form: formIn(address), fields: Object.fromEntries([...own, ...custom]), list: '' };
}

/** Another form or other columns. A view without any column would get the usual ones back, so the last one stays. */
export function withDisplay(
  address: URLSearchParams,
  { form, fields = {} }: Partial<Display>,
): URLSearchParams {
  const next = new URLSearchParams(address);
  if (form) next.set('form', form);
  const changed = Object.entries(fields) as [FieldId | CustomKey, boolean][];
  const gone = changed.flatMap(([name, isShown]) => (isShown ? [] : [name as string]));
  const added = changed.flatMap(([name, isShown]) => (isShown ? [name as string] : []));
  const before = columnsIn(address);
  const columns = [
    ...before.filter((name) => !gone.includes(name)),
    ...added.filter((name) => !before.includes(name)),
  ];
  if (changed.length && columns.length) next.set('columns', columns.join());
  return next;
}

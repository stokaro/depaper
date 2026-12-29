import { describe, expect, it, vi } from 'vitest';
import { filtersFrom, orderFrom, withFilters, withOrder, withPage } from '../documents/list-address.ts';
import { addressOfList, changedViewIn } from './address.ts';
import type { Rule } from './rules.ts';
import {
  displayIn,
  hasOtherFilters,
  isChanged,
  listOf,
  partsOf,
  partsOfList,
  shownAddress,
  stateOf,
  type View,
  withDisplay,
  withoutThisRule,
  withSavedFilters,
} from './state.ts';

vi.mock('../address.ts', () => ({ basePath: '/' }));

const view: View = {
  id: 5,
  name: 'Taxes',
  icon: 'funnel',
  owner: 1,
  filter_rules: [
    { rule_type: 6, value: '3' },
    { rule_type: 21, value: 'invalid' },
    { rule_type: 7, value: 'true' },
  ],
  sort_field: 'title',
  sort_reverse: false,
  page_size: null,
  display_mode: 'table',
  display_fields: ['title', 'tag', 'custom_field_9'],
};
const plain: View = {
  ...view,
  id: 6,
  filter_rules: [],
  sort_field: null,
  display_mode: null,
  display_fields: null,
};
const search = (text = '') => new URLSearchParams(text);
const saved = shownAddress(search(), view);

/** What the browser shows after a change, and what the page then makes of it. */
const goTo = (address: URLSearchParams, one = view) => {
  const place = addressOfList(listOf(address, one));
  return { place, shown: shownAddress(search(place.split('?')[1]), one) };
};

describe('the page of a view', () => {
  it('restores a similarity search and replaces it when a word search is in the address', () => {
    const related = { ...view, filter_rules: [{ rule_type: 21, value: '12' }] };
    const address = shownAddress(search(), related);
    expect(filtersFrom(address)).toEqual({ more_like_id: '12' });
    expect(partsOf(address, related).filter_rules).toEqual(related.filter_rules);
    const words = shownAddress(search('query=car'), related);
    expect(filtersFrom(words)).toEqual({ query: 'car' });
    const other = { ...view, filter_rules: [{ rule_type: 20, value: 'car' }] };
    const source = shownAddress(search('more_like_id=13'), other);
    expect(filtersFrom(source)).toEqual({ more_like_id: '13' });
  });

  it('lays a part of a state from another address over the saved one', () => {
    const own = {
      ...view,
      sort_reverse: true,
      filter_rules: [...view.filter_rules, { rule_type: 48, value: 'car' }],
    };
    const shown = shownAddress(search('sort=created&text=house&correspondent__id=3&page=2'), own);
    expect(filtersFrom(shown)).toEqual({
      tags__id__all: '3',
      is_tagged: 'true',
      text: 'house',
      correspondent__id: '3',
    });
    expect(orderFrom(shown)).toEqual({ field: 'created', descending: false });
    expect(displayIn(shown)).toMatchObject({ form: 'table' });
    expect(shown.get('page')).toBe('2');
    // The page writes the whole state, so a filter that is missing there is one that the user has taken away.
    expect(filtersFrom(shownAddress(search('changed=x&sort=created'), own))).toEqual({});
  });

  it('shows the saved state at its plain address', () => {
    expect(filtersFrom(saved)).toEqual({ tags__id__all: '3', is_tagged: 'true' });
    expect(orderFrom(saved)).toEqual({ field: 'title', descending: false });
    expect(displayIn(saved)).toMatchObject({
      form: 'table',
      fields: { title: true, tag: true, correspondent: false, custom_field_9: true },
    });
    expect(isChanged(saved, view)).toBe(false);
    expect(goTo(saved).place).toBe('/view/5');
  });

  it('has a page of the list, and this is no change', () => {
    const second = withPage(saved, 2);
    expect(isChanged(second, view)).toBe(false);
    expect(goTo(second).place).toBe('/view/5?page=2');
    expect(goTo(second).shown.get('page')).toBe('2');
  });

  it.each([
    ['a filter', withFilters(saved, ['is_tagged'])],
    ['no filter at all', withFilters(saved, ['is_tagged', 'tags__id__all'])],
    ['the order', withOrder(saved, { field: 'title', descending: true })],
    ['the form', withDisplay(saved, { form: 'largeCards' })],
    ['the columns', withDisplay(saved, { fields: { added: true } })],
    ['a rule that the list cannot use', withoutThisRule(saved, view.filter_rules[1] as Rule)],
  ])('keeps a change of %s in its address', (_, changed) => {
    expect(isChanged(changed, view)).toBe(true);
    const { place, shown } = goTo(changed);
    expect(place).toMatch(/^\/view\/5\?.*changed=\w+/);
    expect(isChanged(shown, view)).toBe(true);
    expect(partsOf(shown, view)).toEqual(partsOf(changed, view));
  });

  it('is not changed any more when the user goes back to the saved state by hand', () => {
    const other = withDisplay(withFilters(saved, ['tags__id__all'], { tags__id__in: '3' }), {
      form: 'smallCards',
      fields: { tag: false },
    });
    const back = withDisplay(other, { form: 'table', fields: { tag: true } });
    expect(goTo(back).place).toBe('/view/5');
  });

  it('knows the values of a view that says nothing', () => {
    const address = shownAddress(search(), plain);
    expect(isChanged(withOrder(address, { field: 'created', descending: true }), plain)).toBe(false);
    expect(isChanged(withDisplay(address, { form: 'smallCards' }), plain)).toBe(false);
    const changed = withDisplay(address, { fields: { note: false } });
    expect(isChanged(changed, plain)).toBe(true);
    expect(isChanged(withDisplay(changed, { fields: { note: true } }), plain)).toBe(false);
  });

  it('gets the saved filters back, and keeps the order', () => {
    const without = withoutThisRule(saved, view.filter_rules[1] as Rule);
    const changed = withOrder(withFilters(without, ['is_tagged'], { text: 'car' }), {
      field: 'created',
      descending: false,
    });
    expect(hasOtherFilters(changed, view)).toBe(true);
    const back = withSavedFilters(changed, view);
    expect(hasOtherFilters(back, view)).toBe(false);
    expect(orderFrom(back)).toEqual({ field: 'created', descending: false });
  });

  it('never loses its last column', () => {
    const one = withDisplay(saved, { fields: { tag: false, custom_field_9: false } });
    expect(one.get('columns')).toBe('title');
    expect(withDisplay(one, { fields: { title: false } }).get('columns')).toBe('title');
  });
});

describe('a save', () => {
  const { filter_rules, sort_field, sort_reverse, display_mode, display_fields } = view;
  const same = { filter_rules, sort_field, sort_reverse, display_mode, display_fields };

  it('sends everything back that the user has not changed', () => {
    expect(partsOf(saved, view)).toEqual(same);
    expect(partsOf(withDisplay(saved, { form: 'largeCards' }), view)).toEqual({
      ...same,
      display_mode: 'largeCards',
    });
    expect(partsOf(withOrder(saved, { field: 'added', descending: true }), view)).toEqual({
      ...same,
      sort_field: 'added',
      sort_reverse: true,
    });
  });

  it('keeps a rule that the list cannot use when the user changes the tag', () => {
    const [, similar, tagged] = filter_rules;
    const changed = withFilters(saved, ['tags__id__all'], { tags__id__all: '4' });
    expect(partsOf(changed, view).filter_rules).toEqual([{ rule_type: 6, value: '4' }, similar, tagged]);
  });

  it('keeps an order that the list does not know, until the user chooses one', () => {
    const other = { ...view, sort_field: 'checksum', sort_reverse: true };
    const address = shownAddress(search(), other);
    expect(orderFrom(address)).toBeUndefined();
    expect(partsOf(address, other)).toMatchObject({ sort_field: 'checksum', sort_reverse: true });
    const chosen = withOrder(address, { field: 'title', descending: false });
    expect(partsOf(chosen, other)).toMatchObject({ sort_field: 'title', sort_reverse: false });
  });

  it('of the plain list has the order that the user sees', () => {
    const parts = (text: string) => partsOfList(search(text), { form: 'table', visible: ['title'] });
    expect(parts('is_tagged=0')).toEqual({
      filter_rules: [{ rule_type: 7, value: 'false' }],
      sort_field: 'created',
      sort_reverse: true,
      display_mode: 'table',
      display_fields: ['title'],
    });
    expect(parts('text=car')).toMatchObject({ sort_field: 'score', sort_reverse: true });
    expect(parts('sort=title')).toMatchObject({ sort_field: 'title', sort_reverse: false });
  });
});

describe('the list that a document remembers', () => {
  it('has the filters of the view, and leads back to it', () => {
    const list = listOf(withPage(saved, 3), view);
    expect(filtersFrom(search(list))).toEqual(filtersFrom(saved));
    expect(addressOfList(list)).toBe('/view/5?page=3');
    expect(changedViewIn(list)).toBeUndefined();
  });

  it('says that the view was changed', () => {
    const list = listOf(withFilters(saved, ['is_tagged']), view);
    expect(changedViewIn(list)).toBe(5);
    expect(addressOfList(list)).toMatch(/^\/view\/5\?tags__id__all=3&.*changed=\w+$/);
  });

  it('is the plain list without a view', () => {
    expect(addressOfList('?tags__id__all=3')).toBe('/documents?tags__id__all=3');
    expect(addressOfList('')).toBe('/documents');
    expect(changedViewIn(undefined)).toBeUndefined();
  });
});

describe('a view that somebody else changes meanwhile', () => {
  const newer: View = {
    ...view,
    filter_rules: [{ rule_type: 21, value: 'another invalid ID' }, ...view.filter_rules],
  };

  it('is still compared with the state that the user has begun with', () => {
    const first = goTo(withDisplay(saved, { form: 'largeCards' }));
    expect(first.shown.get('changed')).toBe(stateOf(view));
    // The page has loaded the newer state, and the user goes on.
    const next = goTo(withOrder(first.shown, { field: 'added', descending: true }), newer);
    expect(next.shown.get('changed')).toBe(stateOf(view));
    expect(stateOf(newer)).not.toBe(stateOf(view));
    expect(stateOf({ ...view })).toBe(stateOf(view));
  });

  it('loses only the rule that the user has taken out, also at another place', () => {
    const { shown } = goTo(withoutThisRule(saved, view.filter_rules[1] as Rule));
    const { filter_rules } = partsOf(shown, newer);
    expect(filter_rules).toEqual([newer.filter_rules[0], view.filter_rules[0], view.filter_rules[2]]);
  });
});

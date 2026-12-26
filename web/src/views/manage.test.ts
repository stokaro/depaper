import { describe, expect, it, vi } from 'vitest';

vi.mock('../address.ts', () => ({ basePath: '/' }));

import { hasArrived, isChanged } from '../documents/draft.ts';
import { losersOf } from './losers.ts';
import {
  columnsFor,
  type Drafts,
  fieldsOf,
  hasNewPlaces,
  isIncomplete,
  noPlaces,
  openPlaces,
  openQuestions,
  placeChanges,
  placesAmong,
  refreshAll,
  requestOf,
  type StoredPlaces,
  sidebarOf,
  tidy,
  withEdit,
  withOrder,
  withSwitch,
} from './manage.ts';
import type { View } from './state.ts';

const view = (id: number, more: Partial<View> = {}): View => ({
  id,
  name: `View ${id}`,
  icon: 'funnel',
  owner: 1,
  filter_rules: [],
  sort_field: null,
  sort_reverse: false,
  page_size: null,
  display_mode: null,
  display_fields: null,
  ...more,
});
const views = [view(1), view(2), view(3)];
const none: Drafts = new Map();

describe('the changes of the views', () => {
  it('have only the fields that the user has changed', () => {
    const drafts = withEdit(withEdit(none, view(1), 'name', 'Taxes'), view(1), 'page_size', 5);
    const draft = drafts.get(1);
    expect(draft && requestOf(draft)).toEqual({ name: 'Taxes', page_size: 5 });
  });

  it('have the name without the spaces around it, as the server stores it', () => {
    const draft = withEdit(none, view(1), 'name', ' Taxes ').get(1);
    if (!draft) throw new Error('There is no draft');
    expect(requestOf(tidy(draft))).toEqual({ name: 'Taxes' });
    // The answer to the request got lost, and the server has the change.
    expect(hasArrived(tidy(draft), fieldsOf(view(1, { name: 'Taxes' })))).toBe(true);
    const same = withEdit(none, view(1), 'name', ' View 1').get(1);
    expect(same && isChanged(tidy(same))).toBe(false);
  });

  it('are none when a field has its stored value again', () => {
    const one = view(1, { display_fields: ['title', 'tag'] });
    const changed = withEdit(none, one, 'display_fields', ['title']);
    expect(changed.size).toBe(1);
    // The order of the columns means nothing.
    expect(withEdit(changed, one, 'display_fields', ['tag', 'title']).size).toBe(0);
    expect(withEdit(none, view(1), 'display_fields', []).size).toBe(0);
  });

  it('do not have a number that is none', () => {
    const draft = withEdit(none, view(1), 'page_size', { typed: 'ten' }).get(1);
    expect(draft && isIncomplete(draft)).toBe(true);
    expect(draft && requestOf(draft)).toEqual({});
  });

  it('wait for the user when somebody else has saved the same field', () => {
    const drafts = withEdit(none, view(1), 'name', 'Taxes');
    const other = refreshAll(drafts, new Map([[1, view(1, { page_size: 5 })]])).drafts.get(1);
    expect(openQuestions(other)).toEqual([]);
    const same = refreshAll(drafts, new Map([[1, view(1, { name: 'Bills' })]])).drafts.get(1);
    expect(openQuestions(same)).toEqual(['name']);
  });

  it('are gone with their view, and the page can name it', () => {
    const drafts = withEdit(withEdit(none, view(1), 'name', 'Taxes'), view(2), 'name', 'Bills');
    const next = refreshAll(drafts, new Map([[2, view(2)]]));
    expect([...next.drafts.keys()]).toEqual([2]);
    expect(next.lost).toEqual(['View 1']);
  });
});

describe('the places of the views', () => {
  const stored: StoredPlaces = { sidebar: [3, 1], dashboard: [2, 77], order: [3, 88, 1] };
  const order = (places = noPlaces) => sidebarOf(views, places, stored).map(({ id }) => id);

  it('have the order of the user, and new ones come last', () => {
    expect(order()).toEqual([3, 1]);
    expect(order(withSwitch(noPlaces, stored.sidebar, 'sidebar', 2, true))).toEqual([3, 1, 2]);
  });

  it('are no change after a switch has gone there and back', () => {
    const on = withSwitch(noPlaces, stored.sidebar, 'sidebar', 2, true);
    expect(hasNewPlaces(on)).toBe(true);
    expect(hasNewPlaces(withSwitch(on, stored.sidebar, 'sidebar', 2, false))).toBe(false);
    const sorted = withOrder(noPlaces, stored, views, [1, 3]);
    expect(order(sorted)).toEqual([1, 3]);
    expect(hasNewPlaces(withOrder(sorted, stored, views, [3, 1]))).toBe(false);
  });

  it('change only the lists that the user has touched, and keep a view that this page does not know', () => {
    const shown = withSwitch(noPlaces, stored.dashboard, 'dashboard', 1, true);
    expect(placeChanges(shown, stored)).toEqual({
      'saved_views.dashboard_views_visible_ids': [...stored.dashboard, 1],
    });
    const hidden = withSwitch(noPlaces, stored.sidebar, 'sidebar', 3, false);
    expect(placeChanges(hidden, stored)).toEqual({
      'saved_views.sidebar_views_visible_ids': stored.sidebar.filter((id) => id !== 3),
    });
    const sorted = withOrder(noPlaces, stored, views, [1, 3]);
    expect(placeChanges(sorted, stored)['saved_views.sidebar_views_sort_order']?.slice(0, 2)).toEqual([1, 3]);
  });

  it('keep the place of a view that is not in the sidebar now', () => {
    const hidden = withSwitch(noPlaces, stored.sidebar, 'sidebar', 3, false);
    const both = withOrder(withSwitch(hidden, stored.sidebar, 'sidebar', 2, true), stored, views, [2, 1]);
    expect(placeChanges(both, stored)['saved_views.sidebar_views_sort_order']?.slice(0, 3)).toEqual([
      2, 1, 3,
    ]);
  });

  it('are no change any more when the server has them, or when the moved view is gone', () => {
    const shown = withSwitch(noPlaces, stored.dashboard, 'dashboard', 1, true);
    const after = { ...stored, dashboard: [...stored.dashboard, 1] };
    expect(hasNewPlaces(openPlaces(shown, stored, views))).toBe(true);
    expect(hasNewPlaces(openPlaces(shown, after, views))).toBe(false);
    const sorted = withOrder(noPlaces, stored, views, [1, 3]);
    expect(openPlaces(sorted, stored, views)).toEqual(sorted);
    const left = views.filter(({ id }) => id !== 3);
    const known = new Map(left.map((one) => [one.id, one]));
    expect(hasNewPlaces(openPlaces(placesAmong(sorted, known), stored, left))).toBe(false);
  });

  it('forget a view that is gone', () => {
    const shown = withSwitch(noPlaces, stored.dashboard, 'dashboard', 1, true);
    expect(hasNewPlaces(placesAmong(shown, new Map([[2, view(2)]])))).toBe(false);
  });
});

it('the columns have the order of the table, and an unknown one stays', () => {
  const columns = columnsFor(['custom_field_9', 'tag', 'owner'], ['title', 'tag'], ['custom_field_3']);
  expect(columns).toEqual({ shown: ['tag', 'owner', 'custom_field_9'], hidden: ['title', 'custom_field_3'] });
});

describe('the ones who lose a view', () => {
  const named = (id: number, name: string) => ({ id, name, username: name });
  const myself = { ...named(1, 'Anna'), isSuperuser: false };
  const sharing = { owner: 1, view_users: [1, 2, 3], change_users: [2], view_groups: [7], change_groups: [] };

  it('are the users and groups with a name here, and the number of the others', () => {
    const users = new Map([[2, named(2, 'Bert')]]);
    const groups = new Map([[7, { id: 7, name: 'Family' }]]);
    expect(losersOf(sharing, { users, groups, myself })).toEqual({ names: ['Bert', 'Family'], others: 1 });
  });

  it('are only a number for a user who may not see them', () => {
    expect(losersOf(sharing, { users: null, groups: null, myself })).toEqual({ names: [], others: 3 });
    const own = { ...sharing, view_users: [], change_users: [], view_groups: [] };
    expect(losersOf(own, { users: null, groups: null, myself })).toEqual({ names: [], others: 0 });
  });

  it('have the owner among them, when an administrator deletes the view', () => {
    const users = new Map([[2, named(2, 'Bert')]]);
    const own = { ...sharing, owner: 2, view_users: [], change_users: [], view_groups: [] };
    expect(losersOf(own, { users, groups: new Map(), myself }).names).toEqual(['Bert']);
  });
});

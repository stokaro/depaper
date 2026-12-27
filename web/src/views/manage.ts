/** What the page with all views collects until the user saves: the fields of each view, and where it appears. */

import type { components } from '../api/schema.ts';
import { type CustomKey, isCustomKey } from '../documents/custom-fields.ts';
import { type FieldId, type Form, fieldIds, forms } from '../documents/display.ts';
import { conflicts, type Draft, edit, isChanged, newDraft, refresh } from '../documents/draft.ts';
import { isUnclear, type Unclear } from '../parts/unclear.ts';
import type { PreferenceChanges } from '../preferences/table.ts';
import type { Shelf } from './shown-views.ts';
import type { View } from './state.ts';

/** The fields of a card. The filter, the order and the access of a view are changed somewhere else. */
export interface ViewFields {
  name: string;
  icon: string;
  page_size: number | null | Unclear;
  display_mode: Form | null;
  /** The order means nothing. Empty for the usual fields. */
  display_fields: string[];
}

export type ViewDraft = Draft<ViewFields>;

export const fieldsOf = ({ name, icon, page_size, display_mode, display_fields }: View): ViewFields => ({
  name,
  icon,
  page_size,
  display_mode: forms.find((form) => form === display_mode) ?? null,
  display_fields: display_fields ?? [],
});

/** The draft with the name that the server stores. So the answer has the same one, and it is no surprise. */
export const tidy = (draft: ViewDraft): ViewDraft =>
  draft.edits.name === undefined ? draft : edit(draft, 'name', draft.edits.name.trim());

/** The body of a request, with nothing that the user has not touched. */
export function requestOf({ edits }: ViewDraft) {
  const { page_size, ...others } = edits;
  return {
    // A newer server can have more pictures than this interface knows.
    ...(others as Pick<components['schemas']['PatchedSavedViewRequest'], keyof typeof others>),
    ...(page_size !== undefined && !isUnclear(page_size) && { page_size }),
  };
}

/** Whether the draft has an entry that is no value, for example "ten" as a number. */
export const isIncomplete = ({ edits }: ViewDraft): boolean => isUnclear(edits.page_size);

/** Where the views appear. Both parts belong to the user, and not to the views. */
export interface Places {
  /** Only the switches that the user has changed. */
  shown: Readonly<Record<Shelf, ReadonlyMap<number, boolean>>>;
  /** The views of the sidebar in their new order. */
  order?: readonly number[] | undefined;
}

export const noPlaces: Places = { shown: { sidebar: new Map(), dashboard: new Map() } };

/** What the preferences have at the moment. */
export type StoredPlaces = Readonly<Record<Shelf | 'order', readonly number[]>>;

export const isShown = (places: Places, stored: StoredPlaces, shelf: Shelf, id: number): boolean =>
  places.shown[shelf].get(id) ?? stored[shelf].includes(id);

/** A switch that has its stored state again is no change. `visible` has the stored views of this shelf. */
export function withSwitch(
  places: Places,
  visible: readonly number[],
  shelf: Shelf,
  id: number,
  isOn: boolean,
): Places {
  const next = new Map(places.shown[shelf]);
  if (visible.includes(id) === isOn) next.delete(id);
  else next.set(id, isOn);
  return { ...places, shown: { ...places.shown, [shelf]: next } };
}

/** The views of the sidebar, with the switches and the order that are not saved yet. The others follow by name. */
export function sidebarOf<One extends Pick<View, 'id'>>(
  views: readonly One[],
  places: Places,
  stored: StoredPlaces,
): One[] {
  const order = places.order ?? stored.order;
  const placeOf = ({ id }: One) => (order.includes(id) ? order.indexOf(id) : order.length);
  return views
    .filter(({ id }) => isShown(places, stored, 'sidebar', id))
    .sort((one, other) => placeOf(one) - placeOf(other));
}

const areSame = (one: readonly number[], other: readonly number[]) => one.join() === other.join();

/** The new order, or nothing if the sidebar has it already. */
export function withOrder(
  places: Places,
  stored: StoredPlaces,
  views: readonly Pick<View, 'id'>[],
  order: readonly number[],
): Places {
  const before = sidebarOf(views, { ...places, order: undefined }, stored).map(({ id }) => id);
  return { ...places, order: areSame(before, order) ? undefined : order };
}

/** The same without what the server has already, for example from another tab. */
export function openPlaces(places: Places, stored: StoredPlaces, views: readonly Pick<View, 'id'>[]): Places {
  const open = (shelf: Shelf) =>
    new Map([...places.shown[shelf]].filter(([id, isOn]) => stored[shelf].includes(id) !== isOn));
  const next: Places = { shown: { sidebar: open('sidebar'), dashboard: open('dashboard') } };
  if (!places.order) return next;
  const [before, now] = [next, { ...next, order: places.order }].map((one) =>
    sidebarOf(views, one, stored).map(({ id }) => id),
  ) as [number[], number[]];
  return areSame(before, now) ? next : { ...next, order: places.order };
}

/** The same without the views that are gone. */
export function placesAmong({ shown, order }: Places, views: ReadonlyMap<number, unknown>): Places {
  const among = (switches: ReadonlyMap<number, boolean>) =>
    new Map([...switches].filter(([id]) => views.has(id)));
  return {
    shown: { sidebar: among(shown.sidebar), dashboard: among(shown.dashboard) },
    order: order?.filter((id) => views.has(id)),
  };
}

export const hasNewPlaces = ({ shown, order }: Places): boolean =>
  shown.sidebar.size > 0 || shown.dashboard.size > 0 || order !== undefined;

/** The order as a preference. A view that is not in the sidebar at the moment keeps its place behind the others. */
export const sidebarOrder = (order: readonly number[], stored: readonly number[]): number[] => [
  ...order,
  ...stored.filter((id) => !order.includes(id)),
];

/**
 * The preferences that the user has changed here. A view that this page does not know stays in the lists, because
 * another device can have made it. The server itself takes out a view that somebody deletes.
 */
export function placeChanges(places: Places, stored: StoredPlaces): PreferenceChanges {
  const changes: PreferenceChanges = {};
  for (const shelf of ['sidebar', 'dashboard'] as const) {
    const { [shelf]: switches } = places.shown;
    if (!switches.size) continue;
    const kept = stored[shelf].filter((id) => switches.get(id) !== false);
    const added = [...switches].flatMap(([id, isOn]) => (isOn && !stored[shelf].includes(id) ? [id] : []));
    changes[`saved_views.${shelf}_views_visible_ids`] = [...kept, ...added];
  }
  if (places.order)
    changes['saved_views.sidebar_views_sort_order'] = sidebarOrder(places.order, stored.order);
  return changes;
}

export type Drafts = ReadonlyMap<number, ViewDraft>;

export const isTouched = (drafts: Drafts): boolean => [...drafts.values()].some(isChanged);

/** Changes one field of one view. A view without a change has no draft. */
export function withEdit<Name extends keyof ViewFields>(
  drafts: Drafts,
  view: View,
  name: Name,
  value: ViewFields[Name],
): Drafts {
  return withDraft(drafts, view.id, edit(drafts.get(view.id) ?? newDraft(fieldsOf(view)), name, value));
}

export function withDraft(drafts: Drafts, id: number, draft: ViewDraft | undefined): Drafts {
  const next = new Map(drafts);
  if (draft && isChanged(draft)) next.set(id, draft);
  else next.delete(id);
  return next;
}

/** Takes over newer views. The changes of a view that is gone are gone too, and `lost` has them. */
export function refreshAll(
  drafts: Drafts,
  views: ReadonlyMap<number, View>,
): { drafts: Drafts; lost: string[] } {
  let next = drafts;
  const lost: string[] = [];
  for (const [id, draft] of drafts) {
    const view = views.get(id);
    if (!view) lost.push(draft.stored.name);
    next = withDraft(next, id, view && refresh(draft, fieldsOf(view)));
  }
  return { drafts: next, lost };
}

/** The fields where the user has to decide between the own entry and the one of somebody else. */
export const openQuestions = (draft: ViewDraft | undefined): (keyof ViewFields)[] =>
  draft ? conflicts(draft) : [];

/** All columns that a view can have, in the order of the table. */
export function columnsFor(
  shown: readonly string[],
  offered: readonly FieldId[],
  custom: readonly CustomKey[],
): { shown: string[]; hidden: string[] } {
  // A view can have a column that this user cannot choose. It stays until the user takes it out.
  const all = [
    ...fieldIds.filter((id) => offered.includes(id) || shown.includes(id)),
    ...custom,
    ...shown.filter((name) => isCustomKey(name) && !custom.includes(name)),
  ];
  return {
    shown: all.filter((name) => shown.includes(name)),
    hidden: all.filter((name) => !shown.includes(name)),
  };
}

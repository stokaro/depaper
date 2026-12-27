import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useCallback, useMemo, useState, useSyncExternalStore } from 'react';
import { api, body, RequestError } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { viewsQuery } from '../api/queries.ts';
import { answerLimit } from '../api/server-state.ts';
import {
  conflicts,
  hasArrived,
  isChanged,
  keepOwn,
  refreshAfter,
  stillUnanswered,
  Unanswered,
} from '../documents/draft.ts';
import { useUnsaved } from '../parts/unsaved.tsx';
import { type Json, readPreference } from '../preferences/table.ts';
import { useApp } from '../start/app.tsx';
import {
  type Drafts,
  fieldsOf,
  hasNewPlaces,
  isIncomplete,
  isTouched,
  noPlaces,
  openPlaces,
  type Places,
  placeChanges,
  placesAmong,
  refreshAll,
  requestOf,
  type StoredPlaces,
  tidy,
  type ViewDraft,
  type ViewFields,
  withDraft,
  withEdit,
  withOrder,
  withSwitch,
} from './manage.ts';
import type { Shelf } from './shown-views.ts';
import type { View } from './state.ts';

export const managePath = '/savedviews';

/** The user has to look at the card before the view can be saved. Nothing was sent. */
export class Undecided extends Error {}

type Views = ReadonlyMap<number, View>;

interface Saved {
  /** Why these views were not saved. */
  failures: ReadonlyMap<number, unknown>;
  /** Why the switches and the order were not saved. */
  places: unknown;
}

const placesIn = (preferences: Json): StoredPlaces => ({
  sidebar: readPreference(preferences, 'saved_views.sidebar_views_visible_ids'),
  dashboard: readPreference(preferences, 'saved_views.dashboard_views_visible_ids'),
  order: readPreference(preferences, 'saved_views.sidebar_views_sort_order'),
});

function lostPlaces({ shown, order }: Places, before: Views | undefined, now: Views) {
  return [...(before ?? [])].flatMap(([id, view]) =>
    !now.has(id) && (shown.sidebar.has(id) || shown.dashboard.has(id) || order?.includes(id))
      ? [view.name]
      : [],
  );
}

const nothing: Saved = { failures: new Map(), places: undefined };

/** Everything that the user has changed on the page with all views, and the way to the server. */
export function useViewsForm(views: Views | undefined) {
  const { preferences } = useApp();
  const queries = useQueryClient();
  const known = useSyncExternalStore(preferences.subscribe, preferences.current);
  const stored = useMemo(() => placesIn(known), [known]);
  const [drafts, setDrafts] = useState<Drafts>(new Map());
  const [entered, setPlaces] = useState<Places>(noPlaces);
  const places = useMemo(
    () => openPlaces(entered, stored, [...(views?.values() ?? [])]),
    [entered, stored, views],
  );
  const [last, setLast] = useState<Saved & { isDone: boolean }>({ ...nothing, isDone: false });
  /** The names of the views that somebody else has deleted while they had changes here. */
  const [lost, setLost] = useState<readonly string[]>([]);
  const [seen, setSeen] = useState(views);
  if (views && views !== seen) {
    setSeen(views);
    const next = refreshAll(drafts, views);
    setDrafts(next.drafts);
    setPlaces(placesAmong(entered, views));
    const gone = [...next.lost, ...lostPlaces(entered, seen, views)];
    if (gone.length) setLost([...new Set([...lost, ...gone])]);
  }

  const remember = (view: View) =>
    queries.setQueryData(viewsQuery.queryKey, (known) => {
      const before = known?.get(view.id);
      // The answer to a change does not have the rights of the user.
      return known && before && new Map(known).set(view.id, { ...before, ...view });
    });
  const keep = (id: number, draft: ViewDraft | undefined) =>
    setDrafts((present) => withDraft(present, id, draft));

  const saveOne = async (id: number, draft: ViewDraft, lost: ViewDraft | undefined): Promise<void> => {
    const place = { params: { path: { id } } };
    const read = async () =>
      body(await api.GET('/api/saved_views/{id}/', { ...place, signal: answerLimit() }));
    // The server does not compare the state of a view. So a change of somebody else counts here.
    const now = await read().catch((error) => {
      throw stillUnanswered(error, lost);
    });
    const latest = refreshAfter(tidy(draft), fieldsOf(now), lost);
    remember(now);
    keep(id, latest);
    if (conflicts(latest).length || isIncomplete(latest)) throw new Undecided();
    if (!isChanged(latest)) return;
    if (now.user_can_change === false) throw new Undecided();
    try {
      const saved = body(await api.PATCH('/api/saved_views/{id}/', { ...place, body: requestOf(latest) }));
      if ('name' in saved) remember(saved);
    } catch (error) {
      if (!isAway(error)) throw error;
      // The server can have the changes, although no answer came.
      const after = await read().catch(() => undefined);
      if (!after || !hasArrived(latest, fieldsOf(after))) throw new Unanswered(latest);
      remember(after);
    }
    keep(id, undefined);
  };

  const saving = useMutation({
    mutationFn: async ({ drafts, places, before }: { drafts: Drafts; places: Places; before: Saved }) => {
      const failures = new Map<number, unknown>();
      for (const [id, draft] of drafts) {
        const failure = before.failures.get(id);
        try {
          await saveOne(id, draft, failure instanceof Unanswered ? failure.sent : undefined);
        } catch (error) {
          failures.set(id, error);
          // The next requests would wait as long as this one.
          if (isAway(error) || error instanceof Unanswered) return { failures, places: undefined };
        }
      }
      if (!hasNewPlaces(places)) return { failures, places: undefined };
      try {
        const stored = placesIn(preferences.current());
        // A switch can be the only change. Read the views before dropping the names of those switches.
        const current = await queries.fetchQuery({ ...viewsQuery, staleTime: 0 });
        const gone = lostPlaces(places, views, current);
        if (gone.length) setLost((before) => [...new Set([...before, ...gone])]);
        const remaining = placesAmong(places, current);
        if (hasNewPlaces(remaining))
          await preferences.change(placeChanges(remaining, stored), { isEntry: true });
        setPlaces(noPlaces);
        return { failures, places: undefined };
      } catch (error) {
        return { failures, places: error };
      }
    },
    onSuccess: (result) => setLast({ ...result, isDone: !result.failures.size && !result.places }),
    // A new name can change the order of the cards.
    onSettled: () => queries.invalidateQueries({ queryKey: viewsQuery.queryKey }),
  });

  const hasChanges = isTouched(drafts) || hasNewPlaces(places);
  useUnsaved(hasChanges, managePath);
  // Each card draws again only when something of its own has changed. So these three stay the same.
  const touch = useCallback(
    () => setLast((before) => (before.isDone ? { ...before, isDone: false } : before)),
    [],
  );
  const edit = useCallback(
    <Name extends keyof ViewFields>(view: View, name: Name, value: ViewFields[Name]) => {
      touch();
      setDrafts((present) => withEdit(present, view, name, value));
    },
    [touch],
  );
  /** The user stays with the own entry, and has seen the one of somebody else. */
  const insist = useCallback(
    (id: number, name: keyof ViewFields) =>
      setDrafts((present) => {
        const draft = present.get(id);
        return draft ? withDraft(present, id, keepOwn(draft, name, draft.stored[name])) : present;
      }),
    [],
  );
  const show = useCallback(
    (shelf: Shelf, id: number, isOn: boolean) => {
      touch();
      const visible = readPreference(preferences.current(), `saved_views.${shelf}_views_visible_ids`);
      setPlaces((present) => withSwitch(present, visible, shelf, id, isOn));
    },
    [touch, preferences],
  );
  /** Discarding a draft keeps its place. Deleting the view here gives that place up too. */
  const forget = useCallback(
    (id: number, deleted = false) => {
      setDrafts((present) => withDraft(present, id, undefined));
      if (deleted) {
        const remaining = new Map(views);
        remaining.delete(id);
        setPlaces((present) => placesAmong(present, remaining));
      }
    },
    [views],
  );
  return {
    drafts,
    places,
    stored,
    hasChanges,
    lost,
    isSaving: saving.isPending,
    /** The last save was complete, and nothing has changed since. */
    isDone: last.isDone && !lost.length && !hasChanges,
    failures: last.failures,
    placesError: hasNewPlaces(places) ? last.places : undefined,
    edit,
    insist,
    show,
    forget,
    sort: (order: number[]) => {
      touch();
      setPlaces((present) => withOrder(present, stored, [...(views?.values() ?? [])], order));
    },
    save: () => {
      setLost([]);
      saving.mutate({ drafts, places, before: last });
    },
    discard: () => {
      setLost([]);
      setDrafts(new Map());
      setPlaces(noPlaces);
      setLast({ ...nothing, isDone: false });
    },
  };
}

export type ViewsForm = ReturnType<typeof useViewsForm>;

/** The reason of the server for one field. A name that is taken comes under another name. */
export const reasonsFor = (failure: unknown) => {
  const reasons = failure instanceof RequestError ? failure.reasons : {};
  return { name: reasons.name ?? reasons.error, page_size: reasons.page_size };
};

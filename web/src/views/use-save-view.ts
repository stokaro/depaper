import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import type { Location } from 'react-router';
import { api, body } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { viewsQuery } from '../api/queries.ts';
import { detailsOf } from '../attributes/kinds.ts';
import { filtersFrom } from '../documents/list-address.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { isBelow } from '../parts/here.ts';
import { useFailureText } from '../parts/message.tsx';
import { useUnsaved } from '../parts/unsaved.tsx';
import { useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { changedViewIn } from './address.ts';
import { withoutRule } from './rules.ts';
import { bodyOf, partsOf, stateOf, type View } from './state.ts';

/** The newest state of each view that the user has heard about, for a second attempt to save. */
const seen = new Map<number, string>();

const oneView = (id: number) => ({ params: { path: { id } } });

/** Puts the state of the list into the saved view. The result tells whether it has worked. */
export function useSaveView() {
  const queries = useQueryClient();
  const { text } = useLanguage();
  const failureText = useFailureText();
  const remember = (view: View) =>
    queries.setQueryData(viewsQuery.queryKey, (known) => known && new Map(known).set(view.id, view));
  const saving = useMutation({
    mutationFn: async ({ view, address }: { view: View; address: URLSearchParams }): Promise<boolean> => {
      // Somebody else can have changed the shared view. Their change must not go away without a word.
      const now = body(await api.GET('/api/saved_views/{id}/', oneView(view.id)));
      const state = stateOf(now);
      if (state !== (address.get('changed') ?? stateOf(view)) && state !== seen.get(view.id)) {
        seen.set(view.id, state);
        remember(now);
        notify({ kind: 'alarm', text: text('view-changed-meanwhile', { name: now.name }) });
        return false;
      }
      const saved = body(
        await api.PATCH('/api/saved_views/{id}/', {
          ...oneView(view.id),
          body: bodyOf(partsOf(address, now)),
        }),
      );
      // Without the right to see it any more, the answer has only the number.
      if ('name' in saved) remember(saved);
      notify({ kind: 'good', text: text('view-saved', { name: view.name }) });
      return true;
    },
    onError: (error, { view: { name } }) => {
      // After a lost answer, the newest state of the view says whether the server has it.
      queries.invalidateQueries({ queryKey: viewsQuery.queryKey });
      notify({
        kind: 'alarm',
        text: text(isAway(error) ? 'view-unanswered' : 'view-not-saved', { name }),
        ...(!isAway(error) && { details: detailsOf(error) || failureText(error) }),
      });
    },
  });
  return {
    isSaving: saving.isPending,
    save: (view: View, address: URLSearchParams) => saving.mutateAsync({ view, address }).catch(() => false),
  };
}

/** Why the present state cannot be saved in this view, if there is a reason. */
export type NoSave = 'view-foreign' | 'view-impossible';

export function useNoSave(view: View, address: URLSearchParams): NoSave | undefined {
  const myself = useMyself();
  if (!may(myself, 'change_savedview') || !view.user_can_change) return 'view-foreign';
  return withoutRule(filtersFrom(address)).length ? 'view-impossible' : undefined;
}

/**
 * Asks before the user leaves a changed view. `list` comes from `listOf()`. A document that the user opens from
 * this list keeps it, so the way there and back needs no question.
 */
export function useUnsavedView(list: string | undefined): void {
  const id = changedViewIn(list);
  const { data } = useQuery({ ...viewsQuery, enabled: id !== undefined });
  const view = id === undefined ? undefined : data?.get(id);
  const asks = usePreference('saved_views.warn_on_unsaved_change');
  const address = new URLSearchParams(list);
  const { save } = useSaveView();
  const mayChange = may(useMyself(), 'change_savedview') && !!view?.user_can_change;
  const isPossible = !withoutRule(filtersFrom(address)).length;
  const canSave = mayChange && isPossible;
  const reason = canSave ? 'view-leave-reason' : mayChange ? 'view-leave-impossible' : 'view-leave-foreign';
  const path = `/view/${id}`;
  const isKept = ({ pathname, state }: Location) =>
    isBelow(pathname, path) || (isBelow(pathname, '/documents') && changedViewIn(state?.list) === id);
  useUnsaved(
    asks && view !== undefined,
    path,
    view && {
      title: (text) => text('view-leave', { name: view.name }),
      reason: (text) => text(reason),
      isKept,
      save: canSave ? () => save(view, address) : undefined,
    },
  );
}

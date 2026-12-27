import { type QueryClient, useIsMutating, useMutation, useQueryClient } from '@tanstack/react-query';
import { RequestError } from '../api/client.ts';
import { requestDetails } from '../api/failure.ts';
import { notify } from '../notices/store.ts';
import { useFailureText } from '../parts/message.tsx';
import { useApp } from '../start/app.tsx';
import { allLabelsQuery, changeLabels, type LabelKind, loadLabelsAgain } from './kinds.ts';
import { alsoGone, type LabelRow, rowsOf } from './rows.ts';

interface Result {
  changed: number[];
  /** Nothing is deleted, because more would go than the user knows of. These are the same entries as they are now. */
  now?: LabelRow[];
}

async function remove(queries: QueryClient, kind: LabelKind, asked: readonly LabelRow[]): Promise<Result> {
  const ids = asked.map(({ id }) => id);
  try {
    return await changeLabels(kind, ids, {
      operation: 'delete',
      expected_ids: [...ids, ...alsoGone(asked)],
    });
  } catch (error) {
    if (!(error instanceof RequestError) || error.status !== 409) throw error;
    // The entries can be on any page. If the server does not answer now, it is still sure that nothing is deleted.
    const all = { ...allLabelsQuery(kind, ''), staleTime: 0 };
    const labels = await queries.fetchQuery(all).catch(() => []);
    return { changed: [], now: rowsOf(labels).filter(({ id }) => ids.includes(id)) };
  }
}

/**
 * Deletes labels in one request, so that all of them go or none, and nothing else than the question has named.
 * It goes on when the user opens another page, and the notice says the result there. `onEnd` runs while the page
 * is still open. `askAgain` gets the entries when more lies below them now, and says whether it could ask.
 */
export function useDeletion(kind: LabelKind, askAgain: (rows: LabelRow[]) => boolean, onEnd: () => void) {
  const { language } = useApp();
  const queries = useQueryClient();
  const failureText = useFailureText();
  const mutationKey = ['delete-labels', kind];
  const { mutate } = useMutation({
    mutationKey,
    mutationFn: (rows: readonly LabelRow[]) => remove(queries, kind, rows),
    onSuccess: ({ changed, now }, rows) => {
      if (now) return;
      const { text } = language.current();
      const [only] = rows;
      const message =
        changed.length === 1 && only
          ? text('label-deleted', { name: only.label.name })
          : text('labels-deleted', { kind, count: changed.length });
      notify({ kind: 'good', text: message }, { isKept: true });
    },
    onError: (error) => {
      const { text } = language.current();
      const say = (message: string) =>
        notify({ kind: 'alarm', text: message, details: requestDetails(error, failureText(error)) });
      if (!(error instanceof RequestError) || error.kind === 'away') return say(text('labels-delete-open'));
      // Somebody else has deleted one of them, or has changed who may do it.
      if (error.kind === 'refused' || error.kind === 'forbidden') return say(text('labels-delete-changed'));
      say(`${text('labels-delete-failed')} ${failureText(error)}`);
    },
    // The buttons wait for the new list, so nobody presses on a row that is on its way out.
    onSettled: async (result) => {
      await loadLabelsAgain(queries, kind).catch(() => {});
      if (!result?.now || (result.now.length && askAgain(result.now))) return;
      notify({ kind: 'alarm', text: language.current().text('labels-delete-changed') });
    },
  });
  // The page can open again while the work goes on.
  const isPending = useIsMutating({ mutationKey }) > 0;
  return {
    isPending,
    mutate: (rows: readonly LabelRow[]) => {
      if (!isPending && rows.length)
        mutate(rows, { onSettled: (result) => void (result?.now?.length || onEnd()) });
    },
  };
}

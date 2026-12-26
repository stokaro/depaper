import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { api, body, RequestError } from '../api/client.ts';
import { viewsQuery } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { Failure } from '../parts/message.tsx';
import { type People, usePeople } from '../parts/people.ts';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { readSharing, type Sharing } from '../parts/sharing.ts';
import { useApp } from '../start/app.tsx';
import type { Translate } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { losersOf } from './losers.ts';
import type { View } from './state.ts';
import { viewAccessQuery } from './view-access.tsx';

/** Who else loses the view. Only the ones with a name for this user have it in the sentence. */
function sentenceOf(sharing: Sharing, people: People, text: Translate): string | undefined {
  if (sharing.owner === null) return text('view-delete-of-all');
  const { names, others } = losersOf(sharing, people);
  if (!names.length) return others ? text('view-delete-others', { count: others }) : undefined;
  const all = names.join(', ');
  return text('view-delete-shared', {
    names: others ? text('names-and-more', { names: all, count: others }) : all,
  });
}

/** Deletes a view after a question. The documents stay. */
export function ViewDeletion({
  view: { id, name },
  isOpen,
  onClose,
}: {
  view: View;
  isOpen: boolean;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const { preferences } = useApp();
  const access = useQuery({ ...viewAccessQuery(id), enabled: isOpen });
  const sharing = access.data && readSharing(access.data);
  const people = usePeople(isOpen, [sharing]);
  const isKnown = people.users !== undefined && people.groups !== undefined;
  const deletion = useMutation({
    mutationFn: async () => {
      const answer = await api.DELETE('/api/saved_views/{id}/', { params: { path: { id } } });
      // Somebody else was faster.
      if (answer.response.status !== 404) body(answer);
    },
    onSuccess: () => {
      queries.setQueryData(viewsQuery.queryKey, (known) => {
        const left = known && new Map(known);
        left?.delete(id);
        return left;
      });
      notify({ kind: 'good', text: text('view-deleted', { name }) });
      onClose();
      // The server has taken the view out of the lists of this user too.
      preferences.refresh().catch(() => {});
    },
    onSettled: () => queries.invalidateQueries({ queryKey: viewsQuery.queryKey }),
  });
  const sentence = sharing && isKnown ? sentenceOf(sharing, people, text) : undefined;
  // Without an answer about the access, the user can still delete, and reads why nobody is named.
  const isWaiting = !access.isError && !people.failed && (!sharing || !isKnown);
  const isMissing = access.error instanceof RequestError && access.error.kind === 'missing';
  return (
    <RemovalQuestion
      title={text('view-delete-title')}
      confirm={text('delete')}
      isOpen={isOpen}
      isBusy={deletion.isPending || isWaiting}
      error={deletion.error}
      onConfirm={() => deletion.mutate()}
      onClose={() => {
        deletion.reset();
        onClose();
      }}
    >
      <p>{text('view-delete-reason', { name })}</p>
      {sentence && <p>{sentence}</p>}
      {(access.isError || people.failed) && !isMissing && (
        <Failure error={access.error ?? people.failed?.error}>
          <p>{text('view-delete-unknown')}</p>
        </Failure>
      )}
    </RemovalQuestion>
  );
}

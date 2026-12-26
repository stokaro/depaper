import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { api, body } from '../api/client.ts';
import { viewsQuery } from '../api/queries.ts';
import { answerLimit } from '../api/server-state.ts';
import { conflicts, type Draft, edit, isChanged, newDraft, refresh, shown } from '../documents/draft.ts';
import { OtherOwner } from '../documents/other-owner.tsx';
import { notify } from '../notices/store.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { Message } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import { readSharing, type Sharing, type SharingTyped, writeSharing } from '../parts/sharing.ts';
import { SharingDialog } from '../parts/sharing-dialog.tsx';
import { useLanguage } from '../text/language.tsx';
import type { View } from './state.ts';

/** The view with its shared access. Without `full_perms`, the server does not say who has it. */
export const viewAccessQuery = (id: number) => ({
  queryKey: ['saved-view-access', id],
  queryFn: async () =>
    body(
      await api.GET('/api/saved_views/{id}/', {
        params: { path: { id }, query: { full_perms: true } },
        signal: answerLimit(),
      }),
    ),
  // Each opening begins with the present state.
  gcTime: 0,
  staleTime: 0,
});

/** Somebody else has set another owner meanwhile. */
class Stop extends Error {}

interface Props {
  view: View;
  isOpen: boolean;
  onClose: () => void;
}

export const ViewAccess = (props: Props) => (props.isOpen ? <OpenDialog {...props} /> : null);

/** The owner of a view and its shared access. */
function OpenDialog({ view: { id, name }, onClose }: Props) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const query = viewAccessQuery(id);
  const access = useQuery(query);
  const [draft, setDraft] = useState<Draft<Sharing>>();
  if (!draft && access.data && !access.isFetching) setDraft(newDraft(readSharing(access.data)));
  const [typed, setTyped] = useState<SharingTyped>({});
  const [hasTried, setTried] = useState(false);
  const isOpenEntry = Object.keys(typed).length > 0;
  const people = usePeople(true, [draft?.stored]);
  const save = useMutation({
    mutationFn: async (draft: Draft<Sharing>) => {
      const latest = refresh(draft, readSharing(await query.queryFn()));
      setDraft(latest);
      if (conflicts(latest).length) throw new Stop();
      if (!isChanged(latest)) return true;
      const saved = body(
        await api.PATCH('/api/saved_views/{id}/', {
          params: { path: { id } },
          body: writeSharing(latest.edits),
        }),
      );
      // Without the own access, the answer has only the number.
      return 'name' in saved;
    },
    onSuccess: (isSeen) => {
      notify({ kind: 'good', text: text(isSeen ? 'access-saved' : 'view-no-access', { title: name }) });
      onClose();
    },
    onSettled: () => queries.invalidateQueries({ queryKey: viewsQuery.queryKey }),
  });
  const error = save.error instanceof Stop ? undefined : (save.error ?? access.error ?? undefined);
  return (
    <SharingDialog
      target={{ name }}
      isOpen
      onClose={onClose}
      onSave={() => {
        setTried(isOpenEntry);
        if (!isOpenEntry && draft) save.mutate(draft);
      }}
      isSaving={save.isPending}
      error={error}
      fields={
        draft && {
          value: shown(draft),
          storedOwner: draft.stored.owner,
          onChange: (field, value) => setDraft((present) => present && edit(present, field, value)),
          typed,
          onTyped: (field, next: Typed | undefined) =>
            setTyped(({ [field]: _before, ...others }) => (next ? { ...others, [field]: next } : others)),
          people,
        }
      }
    >
      <p>{text('view-access-help')}</p>
      {hasTried && isOpenEntry && <Message kind="alarm">{text('access-incomplete')}</Message>}
      {draft && <OtherOwner draft={draft} onDraft={setDraft} people={people} />}
    </SharingDialog>
  );
}

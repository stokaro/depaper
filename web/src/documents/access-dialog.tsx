import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery, isStillSeen, withAccess } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import type { Typed } from '../parts/choice-fields.tsx';
import { Message } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import { readSharing, type Sharing, type SharingTyped, writeSharing } from '../parts/sharing.ts';
import { SharingDialog } from '../parts/sharing-dialog.tsx';
import { useLanguage } from '../text/language.tsx';
import {
  conflicts,
  type Draft,
  edit,
  hasArrived,
  isChanged,
  keepOwn,
  newDraft,
  refresh,
  refreshAfter,
  shown,
  Unanswered,
} from './draft.ts';

/** So often a save begins again because somebody else was faster. */
const mostTries = 5;

/** The user has to look at the dialog before anything can be saved. */
class Stop extends Error {}

export interface AccessDialogProps {
  document: Pick<Document, 'id'>;
  title: string;
  isOpen: boolean;
  onClose: () => void;
  /** The user has given the own access away. */
  onNoAccess: () => void;
}

/** Without `full_perms`, the server does not say who has access. */
const readAccess = async (id: number) =>
  body(await api.GET('/api/documents/{id}/', { params: { path: { id }, query: { full_perms: true } } }));

/** The owner of a document and its shared access. */
export function AccessDialog({ document: { id }, title, isOpen, onClose, onNoAccess }: AccessDialogProps) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const people = usePeople(isOpen);
  const [draft, setDraft] = useState<Draft<Sharing>>();
  const [typed, setTyped] = useState<SharingTyped>({});
  const current = useRef(draft);
  useEffect(() => {
    current.current = draft;
  });
  const close = () => {
    setDraft(undefined);
    setTyped({});
    save.reset();
    onClose();
  };
  const access = useQuery({
    queryKey: ['document-access', id],
    queryFn: () => readAccess(id),
    enabled: isOpen && !draft,
    // Each opening begins with the present state.
    gcTime: 0,
    staleTime: 0,
  });
  if (isOpen && !draft && access.data && !access.isFetching) setDraft(newDraft(readSharing(access.data)));

  const save = useMutation({
    mutationFn: async ({ entries, lost }: { entries: Draft<Sharing>; lost: Draft<Sharing> | undefined }) => {
      let latest = entries;
      for (let tries = 1; ; tries += 1) {
        const now = await readAccess(id);
        latest = refreshAfter(latest, readSharing(now), lost);
        const { edits } = latest;
        // The dialog goes the same step, so that it shows what is sent now.
        setDraft((present) => present && refreshAfter(present, readSharing(now), lost));
        if (conflicts(latest).length > 0) throw new Stop();
        if (!isChanged(latest)) return { answer: undefined, sharing: readSharing(now), sent: edits };
        const query = { ...withAccess, unchanged_since: now.modified };
        try {
          const saved = await api.PATCH('/api/documents/{id}/', {
            params: { path: { id }, query },
            body: writeSharing(edits),
          });
          if (saved.response.status === 409 && tries < mostTries) continue;
          return { answer: body(saved), sharing: shown(latest), sent: edits };
        } catch (error) {
          if (!(error instanceof RequestError && error.kind === 'away')) throw error;
          // The server can have the changes, although no answer came.
          const after = await readAccess(id).catch(() => undefined);
          if (!after || !hasArrived(latest, readSharing(after))) throw new Unanswered(latest);
          return { answer: undefined, sharing: readSharing(after), sent: edits };
        }
      }
    },
    onSuccess: async ({ answer, sharing, sent }) => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      const { queryKey } = documentQuery(id);
      if (answer && !isStillSeen(answer)) {
        // The way back asks the server again.
        queries.invalidateQueries({ queryKey, refetchType: 'none' });
        notify({ kind: 'good', text: text('saved-no-access') });
        close();
        return onNoAccess();
      }
      if (answer) {
        await queries.cancelQueries({ queryKey });
        queries.setQueryData(queryKey, answer);
      } else queries.invalidateQueries({ queryKey });
      const next = current.current && refresh(current.current, sharing, sent);
      // The user can go on while the request runs.
      if (next && isChanged(next)) return setDraft(next);
      notify({ kind: 'good', text: text('access-saved', { title }) });
      close();
    },
  });
  const { error } = save;
  const [hasTried, setTried] = useState(false);
  const isOpenEntry = Object.keys(typed).length > 0;
  const foreign = draft && conflicts(draft).includes('owner') ? draft.stored.owner : undefined;
  const ownerName = () => {
    if (foreign == null) return text('filter-no-owner');
    if (foreign === people.myself.id) return people.myself.name;
    return people.users?.get(foreign)?.name ?? text('private');
  };
  const reasons = error instanceof RequestError ? error.reasons : {};
  return (
    <SharingDialog
      target={{ name: title }}
      isOpen={isOpen}
      onClose={close}
      onSave={() => {
        setTried(isOpenEntry);
        const lost = error instanceof Unanswered ? error.sent : undefined;
        if (draft && !isOpenEntry) save.mutate({ entries: draft, lost });
      }}
      isSaving={save.isPending}
      error={
        error instanceof Stop || error instanceof Unanswered
          ? undefined
          : (error ?? access.error ?? undefined)
      }
      fields={
        draft && {
          value: shown(draft),
          storedOwner: draft.stored.owner,
          onChange: (field, value) => setDraft((present) => present && edit(present, field, value)),
          typed,
          onTyped: (field, next: Typed | undefined) =>
            setTyped(({ [field]: _before, ...others }) => (next ? { ...others, [field]: next } : others)),
          people,
          reasons: { owner: reasons.owner },
        }
      }
    >
      {hasTried && isOpenEntry && <Message kind="alarm">{text('access-incomplete')}</Message>}
      {error instanceof Unanswered && <Message kind="alarm">{text('save-unanswered')}</Message>}
      {draft && foreign !== undefined && (
        <Message
          kind="alarm"
          actions={
            <>
              <ActionButton onPress={() => setDraft(edit(draft, 'owner', foreign))}>
                {text('conflict-take')}
              </ActionButton>
              <ActionButton onPress={() => setDraft(keepOwn(draft, 'owner', foreign))}>
                {text('conflict-keep')}
              </ActionButton>
            </>
          }
        >
          {text('access-other-owner', { owner: ownerName() })}
        </Message>
      )}
    </SharingDialog>
  );
}

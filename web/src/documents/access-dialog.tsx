import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery, isStillSeen, withAccess } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import type { Typed } from '../parts/choice-fields.tsx';
import { Message } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import { isGivenAway, readSharing, type Sharing, type SharingTyped, writeSharing } from '../parts/sharing.ts';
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
  stillUnanswered,
  Unanswered,
} from './draft.ts';
import type { DocumentFormState } from './use-document-form.ts';

/** So often a save begins again because somebody else was faster. */
const mostTries = 5;

/** The user has to look at the dialog before anything can be saved. */
class Stop extends Error {}

export interface AccessDialogProps {
  document: Pick<Document, 'id'>;
  title: string;
  isOpen: boolean;
  onClose: () => void;
  /** The entries of the page. Nobody can save them anymore when the own access goes away. */
  entries: Pick<DocumentFormState, 'isChanged' | 'canSave' | 'isSaving' | 'hasFailed' | 'save' | 'discard'>;
  /** The user has given the own access away. The page has no entries then, or the user gives them up. */
  onNoAccess: () => void;
}

interface Saving {
  draft: Draft<Sharing>;
  /** The changes of a save before, if the server did not answer to it. */
  lost: Draft<Sharing> | undefined;
  /** The user gives the entries of the page up. */
  losesEntries: boolean;
}

/** Without `full_perms`, the server does not say who has access. */
const readAccess = async (id: number) =>
  body(await api.GET('/api/documents/{id}/', { params: { path: { id }, query: { full_perms: true } } }));

/** The owner of a document and its shared access. */
export function AccessDialog({
  document: { id },
  title,
  isOpen,
  onClose,
  entries,
  onNoAccess,
}: AccessDialogProps) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const [draft, setDraft] = useState<Draft<Sharing>>();
  const people = usePeople(isOpen, [draft?.stored]);
  const [typed, setTyped] = useState<SharingTyped>({});
  const current = useRef(draft);
  useLayoutEffect(() => {
    current.current = draft;
  });
  const close = () => {
    setDraft(undefined);
    setTyped({});
    setAsks(false);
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
    mutationFn: async ({ draft, lost }: Saving) => {
      let latest = draft;
      for (let tries = 1; ; tries += 1) {
        const now = await readAccess(id).catch((error) => {
          throw stillUnanswered(error, lost);
        });
        latest = refreshAfter(latest, readSharing(now), lost);
        const { edits } = latest;
        // The dialog goes the same step, so that it shows what is sent now. It goes at once, because the next
        // answer can be faster than a later render.
        flushSync(() => setDraft((present) => present && refreshAfter(present, readSharing(now), lost)));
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
    onSuccess: async ({ answer, sharing, sent }, { losesEntries }) => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      const { queryKey } = documentQuery(id);
      if (answer && !isStillSeen(answer)) {
        // The way back asks the server again. A page with entries that the user did not give up asks now, and
        // stays.
        const isEnd = losesEntries || !entries.isChanged;
        queries.invalidateQueries({ queryKey, refetchType: isEnd ? 'none' : 'active' });
        notify({ kind: 'good', text: text('saved-no-access') });
        close();
        return isEnd ? onNoAccess() : undefined;
      }
      // The entries stand on the page, but nobody could save them.
      if (losesEntries && answer?.user_access?.change === false) entries.discard();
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
  /** After this change, perhaps nobody can save the entries of the page. So the user decides first. */
  const isRisk =
    !!draft && entries.isChanged && isGivenAway(draft.stored.owner, shown(draft).owner, people.myself);
  /** The change of a save to which no answer came. */
  const lost = error instanceof Unanswered ? error.sent : undefined;
  /** The user has already said yes to this owner, and only the answer of the server is missing. */
  const hasAgreed =
    !!draft && !!lost && !!save.variables?.losesEntries && shown(lost).owner === shown(draft).owner;
  const [asks, setAsks] = useState(false);
  const isStuck = !entries.isSaving && (entries.hasFailed || !entries.canSave);
  const asked = asks && isRisk && !isOpenEntry && !save.isPending && (isStuck ? 'stuck' : 'first');
  // On a phone, the question is below the part of the dialog that the user sees.
  const question = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (asked) question.current?.scrollIntoView({ block: 'nearest' });
  }, [asked]);
  const send = (losesEntries: boolean) => {
    const { current: draft } = current;
    if (!draft) return;
    // The question has its answer. It does not come back by itself when the save fails.
    setAsks(false);
    save.mutate({ draft, lost, losesEntries });
  };
  return (
    <SharingDialog
      target={{ name: title }}
      isOpen={isOpen}
      onClose={close}
      onSave={() => {
        setTried(isOpenEntry);
        const isQuestion = isRisk && !hasAgreed;
        setAsks(isQuestion);
        if (!isOpenEntry && !isQuestion) send(isRisk);
      }}
      isSaving={save.isPending || entries.isSaving}
      error={error instanceof Stop || lost ? undefined : (error ?? access.error ?? undefined)}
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
      {asked && (
        <div ref={question}>
          <Message
            kind="alarm"
            actions={
              <>
                {entries.canSave && (
                  <ActionButton isDisabled={entries.isSaving} onPress={() => entries.save(() => send(false))}>
                    {text('access-save-entries')}
                  </ActionButton>
                )}
                <ActionButton isDisabled={entries.isSaving} onPress={() => send(true)}>
                  {text('access-lose-entries')}
                </ActionButton>
              </>
            }
          >
            <p>{text('access-entries')}</p>
            {asked === 'stuck' && <p>{text('access-entries-stay')}</p>}
          </Message>
        </div>
      )}
      {lost && <Message kind="alarm">{text('save-unanswered')}</Message>}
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

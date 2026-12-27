import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { api, body } from '../api/client.ts';
import { answerLimit } from '../api/server-state.ts';
import { conflicts, type Draft, edit, isChanged, newDraft, refresh, shown } from '../documents/draft.ts';
import { OtherOwner } from '../documents/other-owner.tsx';
import { notify } from '../notices/store.ts';
import type { Typed } from '../parts/choice-fields.tsx';
import { Message } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import {
  readSharing,
  type Sharing,
  type SharingTyped,
  type StoredSharing,
  writeSharing,
} from '../parts/sharing.ts';
import { SharingDialog } from '../parts/sharing-dialog.tsx';
import { useLanguage } from '../text/language.tsx';
import { loadMailAgain, type MailKind } from './requests.ts';

/** The object with its shared access. Without `full_perms`, the server does not say who has it. */
async function readAccess(kind: MailKind, id: number): Promise<StoredSharing> {
  const options = {
    params: { path: { id }, query: { full_perms: true } },
    signal: answerLimit(),
  };
  return kind === 'account'
    ? body(await api.GET('/api/mail_accounts/{id}/', options))
    : body(await api.GET('/api/mail_rules/{id}/', options));
}

async function changeAccess(kind: MailKind, id: number, change: Partial<Sharing>): Promise<boolean> {
  const options = { params: { path: { id } }, body: writeSharing(change) };
  const saved =
    kind === 'account'
      ? body(await api.PATCH('/api/mail_accounts/{id}/', options))
      : body(await api.PATCH('/api/mail_rules/{id}/', options));
  // Without the own access, the answer has only the number.
  return 'name' in saved;
}

/** Somebody else has set another owner meanwhile. */
class Stop extends Error {}

export interface MailAccessProps {
  kind: MailKind;
  id: number;
  name: string;
  isOpen: boolean;
  onClose: () => void;
}

/** The owner of a mail account or a mail rule, and who else may use it. */
export const MailAccess = (props: MailAccessProps) => (props.isOpen ? <OpenDialog {...props} /> : null);

function OpenDialog({ kind, id, name, onClose }: MailAccessProps) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  const read = () => readAccess(kind, id);
  // Each opening begins with the present state.
  const access = useQuery({ queryKey: ['mail-access', kind, id], queryFn: read, gcTime: 0, staleTime: 0 });
  const [draft, setDraft] = useState<Draft<Sharing>>();
  if (!draft && access.data && !access.isFetching) setDraft(newDraft(readSharing(access.data)));
  const [typed, setTyped] = useState<SharingTyped>({});
  const [hasTried, setTried] = useState(false);
  const isOpenEntry = Object.keys(typed).length > 0;
  const people = usePeople(true, [draft?.stored]);
  const save = useMutation({
    mutationFn: async (entered: Draft<Sharing>) => {
      const latest = refresh(entered, readSharing(await read()));
      setDraft(latest);
      if (conflicts(latest).length) throw new Stop();
      return isChanged(latest) ? changeAccess(kind, id, latest.edits) : true;
    },
    onSuccess: (isSeen) => {
      notify({ kind: 'good', text: text(isSeen ? 'access-saved' : 'mail-no-access', { title: name }) });
      onClose();
    },
    onSettled: () => loadMailAgain(queries),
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
      <p>{text(kind === 'account' ? 'mail-access-account' : 'mail-access-rule')}</p>
      {hasTried && isOpenEntry && <Message kind="alarm">{text('access-incomplete')}</Message>}
      {draft && <OtherOwner draft={draft} onDraft={setDraft} people={people} />}
    </SharingDialog>
  );
}

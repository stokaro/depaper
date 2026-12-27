import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useId, useState } from 'react';
import { api, body } from '../api/client.ts';
import { LabelDialog } from '../attributes/label-dialog.tsx';
import { FieldDialog } from '../custom-fields/field-dialog.tsx';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { Failure } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import { type EditTarget, editors, isLabel } from './search-results.ts';

const loadUserDialog = async () => (await import('../accounts/user-dialog.tsx')).UserDialog;
const loadGroupDialog = async () => (await import('../accounts/group-dialog.tsx')).GroupDialog;

interface Props {
  target: EditTarget;
  isOpen: boolean;
  onClose: () => void;
}

export function SearchEditor({ target, isOpen, onClose }: Props) {
  const { kind, id } = target;
  if (!isOpen) return null;
  if (isLabel(kind)) return <LabelDialog kind={kind} label={{ id }} isOpen onClose={onClose} />;
  if (kind === 'custom_fields') return <FieldDialog id={id} isOpen onClose={onClose} />;
  if (kind === 'users') return <LaterDialog load={loadUserDialog} id={id} isOpen onClose={onClose} />;
  if (kind === 'groups') return <LaterDialog load={loadGroupDialog} id={id} isOpen onClose={onClose} />;
  return <NameEditor kind={kind} id={id} onClose={onClose} />;
}

/** These resources get full management pages of their own. Search can change their name now. */
function NameEditor({
  kind,
  id,
  onClose,
}: Omit<EditTarget, 'kind'> & {
  kind: 'mail_accounts' | 'mail_rules' | 'workflows';
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const formId = useId();
  const client = useQueryClient();
  const [written, setWritten] = useState<string>();
  const path = `/api/${kind}/{id}/` as const;
  const params = { path: { id } };
  const current = useQuery({
    queryKey: ['search-edit', kind, id],
    gcTime: 0,
    queryFn: async ({ signal }) => body(await api.GET(path, { params, signal })).name,
  });
  const change = useMutation({
    mutationFn: async (name: string) => {
      body(await api.PATCH(path, { params, body: { name } }));
    },
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: [kind] });
      onClose();
    },
  });
  const value = written ?? current.data ?? '';
  const canSave = current.isSuccess && value.trim() !== '' && value !== current.data && !change.isPending;
  return (
    <Dialog
      title={text('global-search-rename', { group: text(editors[kind].title) })}
      isOpen
      isForm
      onClose={onClose}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={!canSave}>
            {text('save')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      {current.isPending ? (
        <Loading />
      ) : current.isError ? (
        <Failure error={current.error} onRetry={() => void current.refetch()} />
      ) : (
        <form
          id={formId}
          onSubmit={(event) => {
            event.preventDefault();
            if (canSave) change.mutate(value);
          }}
        >
          <TextInputField label={text('name')} value={value} onChange={setWritten} />
        </form>
      )}
      {change.isError && <Failure error={change.error} />}
    </Dialog>
  );
}

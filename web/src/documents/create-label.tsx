import { useMutation, useQueryClient } from '@tanstack/react-query';
import { type FormEvent, useId, useState, useSyncExternalStore } from 'react';
import { api, body, type Name, RequestError } from '../api/client.ts';
import { correspondentsQuery, documentTypesQuery, tagsQuery } from '../api/queries.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { isGivenAway } from '../parts/sharing.ts';
import { type NewObjectAccess, newestObjectAccess, newObjectAccess } from '../preferences/new-objects.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './document-form.module.css';

/** The kinds that a user can create while filing. A new storage path needs more thought (#98). */
export type NewKind = 'correspondent' | 'document_type' | 'tag';

/** The name, and the owner and the access that the user has chosen for new objects. */
type NewLabel = { name: string } & NewObjectAccess;

const kinds = {
  correspondent: {
    title: 'new-correspondent',
    query: correspondentsQuery,
    create: async (label: NewLabel) => body(await api.POST('/api/correspondents/', { body: label })),
  },
  document_type: {
    title: 'new-type',
    query: documentTypesQuery,
    create: async (label: NewLabel) => body(await api.POST('/api/document_types/', { body: label })),
  },
  tag: {
    title: 'new-tag',
    query: tagsQuery,
    create: async (label: NewLabel) => body(await api.POST('/api/tags/', { body: label })),
  },
} as const;

/** Asks for the name of a new object. Everything else about it can be changed on its own page. */
export function CreateLabel({
  kind,
  suggested,
  onClose,
  onCreated,
}: {
  kind: NewKind;
  /** What the user has typed into the field before. */
  suggested: string;
  onClose: () => void;
  onCreated: (id: number) => void;
}) {
  const { text } = useLanguage();
  const formId = useId();
  const queries = useQueryClient();
  const { preferences } = useApp();
  const [name, setName] = useState(suggested);
  const { title, query, create } = kinds[kind];
  const creation = useMutation({
    mutationFn: async (name: string): Promise<Partial<Name> & { id: number }> =>
      create({ name, ...(await newestObjectAccess(preferences)) }),
    // The field shows the new name only when it is in the list.
    onSuccess: () => queries.invalidateQueries({ queryKey: query.queryKey }),
  });
  const { error } = creation;
  const reason = error instanceof RequestError ? error.reasons.name : undefined;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // The dialog is inside of the form of the document, as React sees it.
    event.stopPropagation();
    if (!name.trim() || creation.isPending) return;
    creation.mutate(name.trim(), {
      // This runs only while the dialog is open. After "cancel" nobody waits for the name.
      onSuccess: ({ id }) => {
        onCreated(id);
        onClose();
      },
    });
  };
  return (
    <Dialog
      isForm
      title={text(title)}
      isOpen
      onClose={onClose}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={!name.trim() || creation.isPending}>
            {text('create')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <form id={formId} className={styles.create} onSubmit={submit} noValidate>
        <TextInputField label={text('name')} value={name} onChange={setName} error={reason} autoFocus />
        <OwnerNote />
        {creation.isError && !reason && <Failure error={error} />}
      </form>
    </Dialog>
  );
}

/** The owner comes from the settings. The user can have forgotten that, or an administrator has deleted the account. */
function OwnerNote() {
  const { text } = useLanguage();
  const { preferences } = useApp();
  const { user } = useMyself();
  const { owner } = newObjectAccess(useSyncExternalStore(preferences.subscribe, preferences.current));
  if (owner === null) return <Message kind="info">{text('new-without-owner')}</Message>;
  if (owner === undefined || !isGivenAway(user.id, owner, user.id)) return null;
  return <Message kind="info">{text('new-for-other-owner')}</Message>;
}

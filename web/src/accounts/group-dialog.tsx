import { TextInputField } from '../parts/fields.tsx';
import { hasMouse } from '../parts/media.ts';
import { useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { AccountDialogFrame, useNotices } from './dialog-frame.tsx';
import { changeGroup, createGroup, type Group, readGroup } from './requests.ts';
import type { Rights } from './rights.ts';
import { RightsFields } from './rights-fields.tsx';
import { type RecordKind, useRecordForm } from './use-record-form.ts';
import type { AccountDialogProps } from './user-dialog.tsx';

const titles = { create: { title: 'new-group' }, change: { title: 'edit-group' } } as const;

interface GroupFields {
  name: string;
  permissions: string[];
}

const groups: RecordKind<GroupFields, Group> = {
  name: 'group',
  first: { name: '', permissions: [] },
  read: readGroup,
  fieldsOf: ({ name, permissions }) => ({ name, permissions }),
  create: createGroup,
  change: changeGroup,
  texts: ['name'],
};

/** Creates or changes a group. */
export function GroupDialog(props: AccountDialogProps) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ id, onClose }: AccountDialogProps) {
  const { text } = useLanguage();
  const myself = useMyself();
  const notices = useNotices(onClose);
  const form = useRecordForm({
    kind: groups,
    id,
    onSaved: ({ fields, isNew }) => notices.saved(fields.name, isNew),
    onFailed: ({ name }, error) => notices.failed(name, error),
  });
  const { values, isNew, reasons, draft } = form;
  const { is_superuser: isSuperuser } = myself.user;
  const rights: Rights | undefined = values && {
    own: values.permissions,
    inherited: new Map(),
    isSuperuser: false,
    mayGive: (code) =>
      isSuperuser || myself.permissions.includes(code) || !!draft?.stored.permissions.includes(code),
  };
  return (
    <AccountDialogFrame
      title={text(titles[isNew ? 'create' : 'change'].title)}
      form={form}
      isEmpty={!values?.name.trim()}
      fields={['name', 'permissions']}
      onSubmit={form.save}
      onClose={onClose}
      conflicts={form.conflicts.map(() => ({ field: text('name'), value: draft?.stored.name ?? '' }))}
    >
      {values && rights && (
        <>
          <TextInputField
            label={text('name')}
            value={values.name}
            onChange={(name) => form.change('name', name)}
            error={reasons.name}
            // On a phone, the focus opens a keyboard over the other fields. A new group needs a name first.
            autoFocus={isNew || hasMouse()}
          />
          <RightsFields
            rights={rights}
            isLimited={!isSuperuser}
            onChange={(own) => form.change('permissions', own)}
            error={reasons.permissions}
          />
        </>
      )}
    </AccountDialogFrame>
  );
}

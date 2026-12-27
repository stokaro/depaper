import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { signInAddress } from '../address.ts';
import type { Name } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { groupsQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import type { Typed } from '../parts/choice-fields.tsx';
import { SecretField, TextInputField } from '../parts/fields.tsx';
import { ManyField } from '../parts/many-field.tsx';
import { hasMouse } from '../parts/media.ts';
import { Failure, Message } from '../parts/message.tsx';
import { useMyself } from '../start/app.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './account-dialog.module.css';
import { AccountDialogFrame, useNotices } from './dialog-frame.tsx';
import {
  changeUser,
  createUser,
  loadAccountsAgain,
  readUser,
  turnOffSecondFactor,
  type User,
} from './requests.ts';
import { inheritedFrom, losesRights, type Rights } from './rights.ts';
import { RightsFields } from './rights-fields.tsx';
import { type RecordKind, useRecordForm } from './use-record-form.ts';

const titles = { create: { title: 'new-user' }, change: { title: 'edit-user' } } as const;

/** The names are the ones of the API. */
export interface UserFields {
  username: string;
  email: string;
  password: string;
  first_name: string;
  last_name: string;
  is_active: boolean;
  is_staff: boolean;
  is_superuser: boolean;
  groups: number[];
  user_permissions: string[];
}

const fieldsOf = (user: User): UserFields => ({
  username: user.username,
  email: user.email,
  // The server never shows it.
  password: '',
  first_name: user.first_name,
  last_name: user.last_name,
  is_active: user.is_active,
  is_staff: user.is_staff,
  is_superuser: user.is_superuser,
  groups: user.groups,
  user_permissions: user.user_permissions,
});

const users: RecordKind<UserFields, User> = {
  name: 'user',
  first: {
    username: '',
    email: '',
    password: '',
    first_name: '',
    last_name: '',
    is_active: true,
    is_staff: false,
    is_superuser: false,
    groups: [],
    user_permissions: [],
  },
  read: readUser,
  fieldsOf,
  // Without a password, nobody can sign in with one. An empty text would be a mistake.
  create: ({ password, ...user }) => createUser({ ...user, ...(password && { password }) }),
  change: changeUser,
  texts: ['username', 'email', 'first_name', 'last_name'],
  secret: 'password',
};

const fieldNames = {
  username: 'account-user-name',
  email: 'user-email',
  password: 'user-password',
  first_name: 'user-first-name',
  last_name: 'user-last-name',
  is_active: 'user-active',
  is_staff: 'user-staff',
  is_superuser: 'user-superuser',
  groups: 'access-groups',
  user_permissions: 'rights',
} as const satisfies Record<keyof UserFields, PlainMessageId>;

export interface AccountDialogProps {
  /** Without it, the dialog creates one. */
  id?: number | undefined;
  isOpen: boolean;
  onClose: () => void;
}

/** Creates or changes a user. */
export function UserDialog(props: AccountDialogProps) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ id, onClose }: AccountDialogProps) {
  const { text } = useLanguage();
  const myself = useMyself();
  const isOwn = id === myself.user.id;
  const notices = useNotices(onClose);
  const form = useRecordForm({
    kind: users,
    id,
    endsSession: (changes) => isOwn && (changes.password !== undefined || changes.is_active === false),
    onSaved: ({ fields, isNew, isSignedOut }) => {
      // The server has ended all sessions of this user, also this one.
      if (isSignedOut) return location.assign(signInAddress(`${location.pathname}${location.search}`));
      notices.saved(fields.username, isNew);
    },
    onFailed: ({ username }, error) => notices.failed(username, error),
  });
  const { values, isNew, reasons, draft } = form;

  const seesGroups = may(myself, 'view_group');
  const { data: groups, error: groupsError, refetch } = useQuery({ ...groupsQuery, enabled: seesGroups });
  const [typed, setTyped] = useState<Typed>();
  const [refusal, setRefusal] = useState<object>();
  /** The server takes this for the text that it shows itself, and would change nothing. */
  const isHiddenText = /^\*+$/.test(values?.password ?? '');
  const isIncomplete = typed !== undefined || isHiddenText;
  const { is_superuser: isSuperuser } = myself.user;
  /** Only a superuser can change these, and the server refuses it to everybody else. */
  const rank = { isReadOnly: !isSuperuser };

  const rightsOf = (fields: UserFields): Rights => ({
    own: fields.user_permissions,
    inherited: inheritedFrom(
      seesGroups ? groups : null,
      fields.groups,
      form.stored?.inherited_permissions ?? [],
    ),
    isSuperuser: fields.is_superuser,
    mayGive: (code) =>
      isSuperuser || myself.permissions.includes(code) || !!draft?.stored.user_permissions.includes(code),
  });
  const rights = values && rightsOf(values);
  const isLosing = isOwn && !!draft && !!rights && losesRights(rightsOf(draft.stored), rights);
  const textOf = (name: keyof UserFields): string => {
    const value = draft?.stored[name];
    if (typeof value === 'boolean') return text(value ? 'yes' : 'no');
    return value ? String(value) : text('no-value');
  };
  return (
    <AccountDialogFrame
      title={text(titles[isNew ? 'create' : 'change'].title)}
      form={form}
      isEmpty={!values?.username.trim()}
      fields={Object.keys(fieldNames)}
      isIncomplete={isIncomplete}
      refusal={refusal}
      onSubmit={() => {
        setRefusal(isIncomplete ? {} : undefined);
        if (!isIncomplete) form.save();
      }}
      onClose={onClose}
      note={isLosing ? text('own-rights-note') : undefined}
      conflicts={form.conflicts.map((name) => ({ field: text(fieldNames[name]), value: textOf(name) }))}
    >
      {values && rights && (
        <>
          <TextInputField
            label={text('account-user-name')}
            value={values.username}
            onChange={(username) => form.change('username', username)}
            hint={text('user-name-hint')}
            error={reasons.username}
            // On a phone, the focus opens a keyboard over the other fields. A new user needs a name first.
            autoFocus={isNew || hasMouse()}
          />
          <TextInputField
            label={text('user-email')}
            value={values.email}
            onChange={(email) => form.change('email', email)}
            hint={text('user-email-hint')}
            error={reasons.email}
          />
          <SecretField
            label={text(isNew ? 'user-password' : 'user-new-password')}
            value={values.password}
            onChange={(password) => form.change('password', password)}
            hint={`${text(isNew ? 'user-password-hint' : 'user-new-password-hint')} ${text('password-rules')}`}
            error={isHiddenText ? text('password-hidden-text') : reasons.password}
          />
          {isOwn && values.password && <Message kind="info">{text('own-password-note')}</Message>}
          <div className={styles.pair}>
            <TextInputField
              label={text('user-first-name')}
              value={values.first_name}
              onChange={(name) => form.change('first_name', name)}
              error={reasons.first_name}
            />
            <TextInputField
              label={text('user-last-name')}
              value={values.last_name}
              onChange={(name) => form.change('last_name', name)}
              error={reasons.last_name}
            />
          </div>
          <CheckField
            label={text('user-active')}
            hint={text('user-active-hint')}
            value={values.is_active}
            onChange={(isOn) => form.change('is_active', isOn)}
            error={reasons.is_active}
          />
          {isOwn && !values.is_active && <Message kind="info">{text('own-inactive-note')}</Message>}
          <CheckField
            {...rank}
            label={text('user-staff')}
            hint={text(isSuperuser ? 'user-staff-hint' : 'user-rank-fixed')}
            value={values.is_staff}
            onChange={(isOn) => form.change('is_staff', isOn)}
            error={reasons.is_staff}
          />
          <CheckField
            {...rank}
            label={text('user-superuser')}
            hint={text(isSuperuser ? 'user-superuser-hint' : 'user-rank-fixed')}
            value={values.is_superuser}
            onChange={(isOn) => form.change('is_superuser', isOn)}
            error={reasons.is_superuser}
          />
          {!isNew && isSuperuser && form.stored?.is_mfa_enabled && <SecondFactor user={form.stored} />}
          {groupsError && <Failure error={groupsError} onRetry={() => void refetch()} />}
          <ManyField<Name>
            label={text('access-groups')}
            value={values.groups}
            onChange={(next) => form.change('groups', next)}
            items={seesGroups ? groups && [...groups.values()] : []}
            isReadOnly={!seesGroups}
            hidden={(count) => text('unknown-groups', { count })}
            empty={text('no-groups')}
            typed={typed}
            onTyped={setTyped}
            error={reasons.groups}
          />
          <RightsFields
            rights={rights}
            isLimited={!isSuperuser}
            onChange={(own) => form.change('user_permissions', own)}
            error={reasons.user_permissions}
          />
        </>
      )}
    </AccountDialogFrame>
  );
}

/** Helps somebody who has lost the phone. It acts at once, and not with the button "Save". */
function SecondFactor({ user }: { user: User }) {
  const { text } = useLanguage();
  const queries = useQueryClient();
  /** Nothing before the first press. */
  const [isAsking, setAsking] = useState<boolean>();
  const turnOff = useMutation({
    mutationFn: () => turnOffSecondFactor(user.id),
    onSettled: () => loadAccountsAgain(queries),
  });
  const result = useRef<HTMLParagraphElement>(null);
  const { isSuccess: isOff } = turnOff;
  // The button with the focus is gone.
  useEffect(() => {
    if (isOff) result.current?.focus();
  }, [isOff]);
  if (isOff) {
    return (
      <p ref={result} tabIndex={-1} className={styles.done}>
        {text('user-factor-gone', { name: user.username })}
      </p>
    );
  }
  return (
    <section className={styles.factor} aria-label={text('user-factor')}>
      <p>{text('user-factor-on')}</p>
      {isAsking ? (
        <Message
          kind="info"
          actions={
            <>
              <ActionButton isDisabled={turnOff.isPending} onPress={() => turnOff.mutate()}>
                {text('user-factor-off')}
              </ActionButton>
              <ActionButton autoFocus onPress={() => setAsking(false)}>
                {text('cancel')}
              </ActionButton>
            </>
          }
        >
          {text('user-factor-ask', { name: user.username })}
        </Message>
      ) : (
        <ActionButton autoFocus={isAsking === false} onPress={() => setAsking(true)}>
          {text('user-factor-off')}
        </ActionButton>
      )}
      {turnOff.error &&
        (isAway(turnOff.error) ? (
          <Message kind="alarm">{text('user-factor-open')}</Message>
        ) : (
          <Failure error={turnOff.error} />
        ))}
    </section>
  );
}

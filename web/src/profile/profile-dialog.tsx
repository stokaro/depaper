import { useIsMutating, useQueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { AccountDialogFrame, useNotices } from '../accounts/dialog-frame.tsx';
import { type RecordKind, useRecordForm } from '../accounts/use-record-form.ts';
import { signInAddress } from '../address.ts';
import { isChanged } from '../documents/draft.ts';
import { Dialog } from '../parts/dialog.tsx';
import { SecretField, TextInputField } from '../parts/fields.tsx';
import { Message } from '../parts/message.tsx';
import { useMyself } from '../start/app.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { ConnectedAccounts } from './connected-accounts.tsx';
import { FactorPart } from './factor-part.tsx';
import styles from './profile.module.css';
import { changeProfile, type Profile, readProfile } from './requests.ts';
import { TokenPart } from './token-part.tsx';

/** Milliseconds to read that the password is new. */
const readingTime = 2000;

/** The names are the ones of the API. */
interface ProfileFields {
  email: string;
  password: string;
  first_name: string;
  last_name: string;
}

const profile: RecordKind<ProfileFields, Profile & { id: number }> = {
  name: 'profile',
  first: { email: '', password: '', first_name: '', last_name: '' },
  read: async (id) => ({ ...(await readProfile()), id }),
  // The server never shows the password.
  fieldsOf: ({ email, first_name, last_name }) => ({ email, password: '', first_name, last_name }),
  create: () => Promise.reject(new Error('Nobody creates an own account here')),
  change: (_, changes) => changeProfile(changes),
  texts: ['email', 'first_name', 'last_name'],
  secret: 'password',
};

const fieldNames = {
  email: 'user-email',
  password: 'user-new-password',
  first_name: 'user-first-name',
  last_name: 'user-last-name',
} as const satisfies Record<keyof ProfileFields, PlainMessageId>;

const leave = () => location.assign(signInAddress(`${location.pathname}${location.search}`));

/** Lets users change their own account. This needs no permission. */
export function ProfileDialog(props: { isOpen: boolean; onClose: () => void }) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ onClose }: { onClose: () => void }) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const notices = useNotices(onClose);
  const [isSignedOut, setSignedOut] = useState(false);
  const form = useRecordForm({
    kind: profile,
    id: user.id,
    endsSession: (changes) => changes.password !== undefined,
    onSaved: ({ isSignedOut }) => {
      if (isSignedOut) return setSignedOut(true);
      notices.saved(user.username, false);
    },
    onFailed: (_, error) => notices.failed(user.username, error),
  });
  const { values, draft, reasons, stored } = form;
  const queries = useQueryClient();
  const pending = useIsMutating({ mutationKey: ['profile-change'] });
  const isHiddenText = /^\*+$/.test(values?.password ?? '');
  const [again, setAgain] = useState({ email: '', password: '' });
  /** A typing mistake in one of these would shut the user out. An empty address cannot have one. */
  const needsAgain = {
    email: !!values?.email.trim() && values.email.trim() !== draft?.stored.email,
    password: !!values?.password,
  };
  const differs = (name: keyof typeof again) =>
    needsAgain[name] &&
    (name === 'password' ? again.password !== values?.password : again.email.trim() !== values?.email.trim());
  const mistake = (name: keyof typeof again) =>
    again[name] && differs(name) ? text('profile-differs') : undefined;

  // Escape can arrive before React has drawn the disabled buttons.
  const changing = () => queries.isMutating({ mutationKey: ['profile-change'] }) > 0;
  if (isSignedOut) return <Goodbye />;
  return (
    <AccountDialogFrame
      title={text('account')}
      form={form}
      isLocked={pending > 0 || (form.isSaving && needsAgain.password)}
      isEmpty={differs('email') || differs('password') || isHiddenText}
      fields={Object.keys(fieldNames)}
      onSubmit={() => {
        if (!changing()) form.save();
      }}
      onClose={() => {
        if (!changing() && !(form.isSending() && needsAgain.password)) onClose();
      }}
      conflicts={form.conflicts.map((name) => ({
        field: text(fieldNames[name]),
        value: draft?.stored[name] || text('no-value'),
      }))}
      others={
        stored && (
          <div inert={form.isSaving} className={styles.actions}>
            <TokenPart hadToken={stored.has_auth_token === true} />
            <FactorPart isOn={stored.is_mfa_enabled} />
            <ConnectedAccounts profile={stored} edited={!!draft && isChanged(draft)} />
          </div>
        )
      }
    >
      {values && (
        <>
          <TextInputField
            label={text('account-user-name')}
            value={user.username}
            onChange={() => {}}
            hint={text('profile-fixed-name')}
            isReadOnly
          />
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
          <TextInputField
            label={text('user-email')}
            value={values.email}
            onChange={(email) => form.change('email', email)}
            hint={text('profile-email-hint')}
            error={reasons.email}
          />
          {needsAgain.email && (
            <TextInputField
              label={text('profile-email-again')}
              value={again.email}
              onChange={(email) => setAgain((before) => ({ ...before, email }))}
              error={mistake('email')}
            />
          )}
          <SecretField
            label={text(stored?.has_usable_password ? 'user-new-password' : 'user-password')}
            value={values.password}
            onChange={(password) => form.change('password', password)}
            hint={`${text('profile-password-hint')} ${text('password-rules')}`}
            error={isHiddenText ? text('password-hidden-text') : reasons.password}
          />
          {needsAgain.password && (
            <>
              <SecretField
                label={text('profile-password-again')}
                showLabel={text('secret-show-again')}
                value={again.password}
                onChange={(password) => setAgain((before) => ({ ...before, password }))}
                error={mistake('password')}
              />
              <Message kind="info">
                {text('own-password-note')}
                {stored?.has_auth_token && ` ${text('profile-password-token')}`}
              </Message>
            </>
          )}
        </>
      )}
    </AccountDialogFrame>
  );
}

/** The server has ended all sessions of the user, also this one. */
function Goodbye() {
  const { text } = useLanguage();
  useEffect(() => {
    const timer = setTimeout(leave, readingTime);
    return () => clearTimeout(timer);
  }, []);
  return (
    <Dialog title={text('account')} isOpen onClose={leave} actions={null}>
      <Message kind="good">{text('profile-password-saved')}</Message>
    </Dialog>
  );
}

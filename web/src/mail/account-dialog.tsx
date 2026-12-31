import { useMutation } from '@tanstack/react-query';
import { useRef, useState } from 'react';
import formStyles from '../accounts/account-dialog.module.css';
import { AccountDialogFrame, useNotices } from '../accounts/dialog-frame.tsx';
import { type RecordKind, useRecordForm } from '../accounts/use-record-form.ts';
import type { Draft } from '../documents/draft.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { SecretField, TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { hasMouse } from '../parts/media.ts';
import { Failure, Message } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import {
  type AccountFields,
  accountChange,
  accountFieldsOf,
  changedDestination,
  firstAccount,
  needsPassword,
  portAfter,
  type Security,
  storedPassword,
} from './account.ts';
import styles from './mail.module.css';
import {
  changeMailAccount,
  createMailAccount,
  loadMailAgain,
  type MailAccount,
  readMailAccount,
  testMailAccount,
} from './requests.ts';

const accounts: RecordKind<AccountFields, MailAccount> = {
  name: 'mail-account',
  first: firstAccount,
  read: readMailAccount,
  fieldsOf: accountFieldsOf,
  create: ({ imap_port, ...account }) => createMailAccount({ ...account, imap_port: imap_port ?? 0 }),
  change: (id, changes) => changeMailAccount(id, accountChange(changes)),
  texts: ['name', 'imap_server', 'username', 'character_set'],
  secret: 'password',
  needsLook: changedDestination,
  loadAgain: loadMailAgain,
};

const fieldNames = {
  name: 'name',
  imap_server: 'mail-server',
  imap_port: 'mail-port',
  imap_security: 'mail-security',
  username: 'mail-user',
  password: 'mail-password',
  is_token: 'mail-token',
  character_set: 'mail-character-set',
} as const satisfies Record<keyof AccountFields, PlainMessageId>;

export const securityNames = {
  1: 'mail-security-none',
  2: 'mail-security-tls',
  3: 'mail-security-starttls',
} as const satisfies Record<Security, PlainMessageId>;

interface Props {
  /** Without it, the dialog creates one. */
  id?: number | undefined;
  isOpen: boolean;
  onClose: () => void;
}

/** Creates or changes a mail account, and tries its login. */
export function MailAccountDialog(props: Props) {
  // Each opening begins from new, so no password stays in the page.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ id, onClose }: Props) {
  const { text } = useLanguage();
  const hide = useRef<() => void>(null);
  const notices = useNotices(onClose);
  const form = useRecordForm({
    kind: accounts,
    id,
    onSaved: ({ fields, isNew }) => notices.saved(fields.name, isNew),
    onFailed: ({ name }, error) => notices.failed(name, error),
  });
  const { values, isNew, reasons, draft } = form;
  const [refusal, setRefusal] = useState<object>();
  const hasNoPort = !!values && values.imap_port === null;
  const wantsPassword = !!values && needsPassword(isNew ? undefined : draft?.stored, values);
  const hasNoLogin = !values?.imap_server.trim() || !values.username.trim();
  const textOf = (name: keyof AccountFields): string => {
    const value = draft?.stored[name];
    if (name === 'imap_security') return text(securityNames[(value ?? 2) as Security]);
    if (typeof value === 'boolean') return text(value ? 'yes' : 'no');
    return value ? String(value) : text('no-value');
  };
  const passwordHint = () => {
    if (isNew) return text('mail-password-hint');
    const account = form.stored;
    if (!wantsPassword && account?.is_token && (account.account_type === 2 || account.account_type === 3))
      return text('mail-provider-token-hint');
    return text(wantsPassword ? 'mail-password-again' : 'mail-password-stored');
  };
  return (
    <AccountDialogFrame
      title={isNew ? text('new-mail-account') : text('edit-mail-account')}
      form={form}
      note={form.needsLook ? text('mail-check-destination') : undefined}
      isNoteAlarm
      isEmpty={hasNoLogin || !values?.name.trim()}
      fields={Object.keys(fieldNames)}
      isIncomplete={hasNoPort || wantsPassword}
      refusal={refusal}
      onSubmit={() => {
        const isIncomplete = hasNoPort || wantsPassword;
        setRefusal(isIncomplete ? {} : undefined);
        if (!isIncomplete) form.save();
      }}
      onClose={onClose}
      conflicts={form.conflicts.map((name) => ({ field: text(fieldNames[name]), value: textOf(name) }))}
    >
      {values && (
        <>
          <TextInputField
            label={text('name')}
            value={values.name}
            onChange={(name) => form.change('name', name)}
            hint={text('mail-account-name-hint')}
            error={reasons.name}
            autoFocus={isNew || hasMouse()}
          />
          <TextInputField
            label={text('mail-server')}
            value={values.imap_server}
            onChange={(server) => form.change('imap_server', server)}
            hint={text('mail-server-hint')}
            error={values.imap_server.includes('@') ? text('mail-server-address') : reasons.imap_server}
          />
          <div className={formStyles.pair}>
            <SelectField<`${Security}`>
              label={text('mail-security')}
              value={`${values.imap_security}`}
              groups={[
                {
                  title: '',
                  options: ([2, 3, 1] as const).map((one) => ({
                    id: `${one}` as const,
                    label: text(securityNames[one]),
                  })),
                },
              ]}
              onChange={(next) => {
                const security = Number(next) as Security;
                form.change('imap_port', portAfter(values.imap_port, values.imap_security, security));
                form.change('imap_security', security);
              }}
              hint={values.imap_security === 1 ? text('mail-security-none-hint') : undefined}
              error={reasons.imap_security}
            />
            <WholeNumberField
              label={text('mail-port')}
              value={values.imap_port}
              onChange={(port) => form.change('imap_port', port)}
              error={hasNoPort && refusal ? text('mail-port-missing') : reasons.imap_port}
            />
          </div>
          <TextInputField
            label={text('mail-user')}
            value={values.username}
            onChange={(username) => form.change('username', username)}
            hint={text('mail-user-hint')}
            error={reasons.username}
          />
          <SecretField
            hide={hide}
            label={text(values.is_token ? 'mail-token-field' : 'mail-password')}
            value={values.password}
            onChange={(password) => form.change('password', password)}
            hint={passwordHint()}
            isStored={!isNew && !wantsPassword}
            error={wantsPassword && refusal ? text('mail-password-missing') : reasons.password}
          />
          <CheckField
            label={text('mail-token')}
            hint={text('mail-token-hint')}
            value={values.is_token}
            onChange={(isToken) => form.change('is_token', isToken)}
            error={reasons.is_token}
          />
          <TextInputField
            label={text('mail-character-set')}
            value={values.character_set}
            onChange={(set) => form.change('character_set', set)}
            hint={text('mail-character-set-hint')}
            error={reasons.character_set}
          />
          {draft && (
            <ConnectionTest
              onBeforeTest={() => hide.current?.()}
              id={id}
              draft={draft}
              values={values}
              isIncomplete={hasNoLogin || hasNoPort || wantsPassword}
            />
          )}
        </>
      )}
    </AccountDialogFrame>
  );
}

/** Tests the form without saving its edits. The server may renew a stored token. */
function ConnectionTest({
  onBeforeTest,
  id,
  draft,
  values,
  isIncomplete,
}: {
  onBeforeTest: () => void;
  id: number | undefined;
  draft: Draft<AccountFields>;
  values: AccountFields;
  isIncomplete: boolean;
}) {
  const { text } = useLanguage();
  /** The entries of the last test. Its result says nothing about others. */
  const [tested, setTested] = useState<Draft<AccountFields>>();
  const test = useMutation({
    mutationFn: () =>
      testMailAccount({
        ...values,
        imap_port: values.imap_port ?? 0,
        password: values.password || storedPassword,
        ...(id !== undefined && { id }),
      }),
    // It has the password.
    gcTime: 0,
  });
  const isCurrent = tested === draft;
  const result = () => {
    if (test.isPending) return <p className={styles.waiting}>{text('mail-testing')}</p>;
    if (!isCurrent) return null;
    if (test.error) return <Failure error={test.error} />;
    if (!test.isSuccess) return null;
    if (test.data === undefined) return <Message kind="good">{text('mail-test-good')}</Message>;
    return (
      <Message kind="alarm">
        <p>{test.data}</p>
        <p>{text('mail-test-help')}</p>
      </Message>
    );
  };
  return (
    <section className={styles.test} aria-label={text('mail-test')}>
      <ActionButton
        isDisabled={isIncomplete || test.isPending}
        onPress={() => {
          onBeforeTest();
          setTested(draft);
          test.mutate();
        }}
      >
        {text('mail-test')}
      </ActionButton>
      <div role="status">{result()}</div>
    </section>
  );
}

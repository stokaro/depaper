import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { useSearchParams } from 'react-router';
import { api, body, type Myself, RequestError } from '../api/client.ts';
import { isAway, requestDetails } from '../api/failure.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { LooseCheck } from '../parts/check-field.tsx';
import { type Deed, Deeds } from '../parts/deeds.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { useIsHere } from '../parts/here.ts';
import {
  CopyIcon,
  DownloadIcon,
  EditIcon,
  MailIcon,
  PeopleIcon,
  PlusIcon,
  TrashIcon,
} from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, Message, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { RowButton } from '../parts/row-link.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { Table } from '../parts/table.tsx';
import { useSwitch } from '../parts/use-switch.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { TurnedOff } from '../workflows/turned-off.tsx';
import styles from './mail.module.css';
import {
  changeMailRule,
  deleteMailObject,
  fetchMails,
  loadMailAgain,
  type MailAccount,
  type MailKind,
  type MailRule,
  mailAccountsQuery,
  mailRulesQuery,
  readMailRule,
} from './requests.ts';
import { actions, emptyingOf, type MailAction, type RuleFields, ruleFieldsOf } from './rule.ts';
import { actionNames, emptyingWords } from './words.ts';

const loadAccountDialog = async () => (await import('./account-dialog.tsx')).MailAccountDialog;
const loadRuleDialog = async () => (await import('./rule-dialog.tsx')).MailRuleDialog;
const loadAccess = async () => (await import('./mail-access.tsx')).MailAccess;
const loadRecords = async () => (await import('./records-dialog.tsx')).MailRecordsDialog;

/** Without the own access, the answer has only the number of the rule. */
const changeRule = async (id: number, enabled: boolean) => {
  const answer = await changeMailRule(id, { enabled });
  return { enabled: 'enabled' in answer ? answer.enabled : enabled };
};

/** The mailboxes, and the rules that say which mails become documents. */
export function MailPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  const accounts = useQuery({ ...mailAccountsQuery, enabled: may(myself, 'view_mailaccount') });
  const seesRules = may(myself, 'view_mailrule');
  const rules = useQuery({ ...mailRulesQuery, enabled: seesRules });
  return (
    <Page title={text('title-mail')}>
      <Accounts list={accounts} rules={seesRules ? rules.data : undefined} />
      {seesRules && <Rules list={rules} accounts={accounts.data} />}
    </Page>
  );
}

interface List<Item> {
  data: Item[] | undefined;
  dataUpdatedAt: number;
  error: Error | null;
  refetch: () => unknown;
}

/** Why a user can do nothing with an entry of somebody else. One cause has one sentence for all buttons. */
function useReasons() {
  const { text } = useLanguage();
  return ({ user_access: access }: MailAccount | MailRule) => {
    const other = text('mail-of-other');
    if (!access?.change && !access?.share && !access?.delete)
      return { change: other, share: other, delete: other };
    return {
      change: access.change ? undefined : text('label-not-changeable'),
      share: access.share ? undefined : text('mail-not-shareable'),
      delete: access.delete ? undefined : text('label-not-deletable'),
    };
  };
}

const providerPages = {
  gmail_oauth_url: 'https://accounts.google.com/o/oauth2/v2/auth',
  outlook_oauth_url: 'https://login.microsoftonline.com/common/oauth2/v2.0/authorize',
} as const;
type Provider = keyof typeof providerPages;

function signInPage(myself: Myself, provider: Provider) {
  const value = myself.settings[provider];
  return typeof value === 'string' && value.startsWith(`${providerPages[provider]}?`) ? value : undefined;
}

/** A sign-in link has a short lifetime. Ask again when somebody uses the button. */
function Providers() {
  const myself = useMyself();
  const { text } = useLanguage();
  const isHere = useIsHere('/mail', false);
  const connect = useMutation({
    mutationFn: async (provider: Provider) => {
      const current = body(await api.GET('/api/ui_settings/'));
      const href = signInPage(current, provider);
      if (!href || current.user.id !== myself.user.id || !may(current, 'add_mailaccount'))
        throw new Error('Mail provider unavailable');
      return href;
    },
    onSuccess: (href) => {
      if (isHere()) location.assign(href);
    },
    onError: () => {
      if (isHere()) notify({ kind: 'alarm', text: text('mail-connect-failed') });
    },
  });
  const button = (provider: Provider, name: string) =>
    signInPage(myself, provider) && (
      <ActionButton isDisabled={connect.isPending} onPress={() => connect.mutate(provider)}>
        {name}
      </ActionButton>
    );
  return (
    <>
      {button('gmail_oauth_url', text('mail-connect-gmail'))}
      {button('outlook_oauth_url', text('mail-connect-outlook'))}
    </>
  );
}

function useMailReturn(edit: ((id: number) => void) | undefined) {
  const [address, setAddress] = useSearchParams();
  const { text } = useLanguage();
  const last = useRef<URLSearchParams | undefined>(undefined);
  useEffect(() => {
    const status = address.get('oauth_success');
    if (status === null || last.current === address) return;
    last.current = address;
    const value = address.get('account_id') ?? '';
    const id = Number(value);
    const remaining = new URLSearchParams(address);
    remaining.delete('oauth_success');
    remaining.delete('account_id');
    setAddress(remaining, { replace: true });
    if (status !== '1' || !/^[1-9]\d*$/.test(value) || !Number.isSafeInteger(id)) {
      notify({ kind: 'alarm', text: text('mail-connect-failed') });
      return;
    }
    notify({ kind: 'good', text: text(edit ? 'mail-connected' : 'mail-connected-readonly') });
    edit?.(id);
  }, [address, setAddress, text, edit]);
}

function Accounts({ list, rules }: { list: List<MailAccount>; rules: MailRule[] | undefined }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const isPhone = useNarrow('phone');
  const reasonsOf = useReasons();
  const editing = useOpen<number | undefined>();
  const sharing = useOpen<MailAccount>();
  const asking = useDeletion(list);
  const fetching = useFetch();
  const { data } = list;
  const mayAdd = may(myself, 'add_mailaccount');
  const mayChange = may(myself, 'change_mailaccount');
  useMailReturn(mayChange ? editing.open : undefined);

  /** Only a superuser sees every rule, so for everybody else, there can be one that is not in the list. */
  const seesNoRule = ({ id }: MailAccount) =>
    !!rules && !rules.some((rule) => rule.account === id && rule.enabled);
  const whyNoFetch = (account: MailAccount): string | undefined => {
    const { owner } = account;
    const { is_superuser: isSuperuser } = myself.user;
    if (owner !== null && owner !== myself.user.id && !isSuperuser)
      return reasonsOf(account).change === text('mail-of-other')
        ? text('mail-of-other')
        : text('mail-fetch-owner');
    return isSuperuser && seesNoRule(account) ? text('mail-fetch-no-rule') : undefined;
  };
  const deedsOf = (account: MailAccount): Deed[] => {
    const { name } = account;
    const why = reasonsOf(account);
    return [
      mayAdd && {
        id: 'fetch',
        text: text('mail-fetch'),
        label: text('mail-fetch-of', { name }),
        icon: <DownloadIcon />,
        reason: whyNoFetch(account),
        run: () => fetching.mutate({ ...account, seesNoRule: seesNoRule(account) }),
      },
      mayChange && {
        id: 'edit',
        text: text('edit'),
        label: text('label-edit', { name }),
        icon: <EditIcon />,
        reason: why.change,
        run: () => editing.open(account.id),
      },
      mayChange && {
        id: 'share',
        text: text('access'),
        label: text('access-title', { name }),
        icon: <PeopleIcon />,
        reason: why.share,
        run: () => sharing.open(account),
      },
      may(myself, 'delete_mailaccount') && {
        id: 'delete',
        text: text('delete'),
        label: text('label-delete', { name }),
        icon: <TrashIcon />,
        reason: why.delete,
        run: () => asking.open(account),
      },
    ].filter((deed) => deed !== false);
  };
  const name = (account: MailAccount) => (
    <EntryName
      name={account.name}
      onOpen={mayChange && account.user_access?.change ? () => editing.open(account.id) : undefined}
    >
      <span className={styles.more} translate="no">
        {text('mail-kind', { kind: account.account_type })}
      </span>
      {isPhone && (
        <span className={styles.more} dir="auto">
          {account.imap_server}
        </span>
      )}
    </EntryName>
  );
  const own = asking.item;
  const itsRules = own ? (rules?.filter((rule) => rule.account === own.id) ?? []) : [];
  return (
    <Section
      title={text('mail-accounts')}
      stays={asking.stays}
      action={text('new-mail-account')}
      connections={<Providers />}
      onAdd={mayAdd ? () => editing.open(undefined) : undefined}
      list={list}
    >
      {data?.length === 0 && (
        <EmptyState title={text('mail-accounts-none')}>
          <p>{text('mail-accounts-none-help')}</p>
        </EmptyState>
      )}
      {data && data.length > 0 && (
        <Table<MailAccount>
          label={text('mail-accounts')}
          items={data}
          columns={[
            { title: text('name'), cell: name },
            ...(isPhone
              ? []
              : [
                  {
                    title: text('mail-server'),
                    cell: ({ imap_server }: MailAccount) => <bdi className={styles.long}>{imap_server}</bdi>,
                  },
                  {
                    title: text('mail-user'),
                    cell: ({ username }: MailAccount) => <bdi className={styles.long}>{username}</bdi>,
                  },
                ]),
            {
              title: text('labels-actions'),
              cell: (account) => <Deeds name={account.name} deeds={deedsOf(account)} />,
            },
          ]}
        />
      )}
      <LaterDialog
        load={loadAccountDialog}
        id={editing.item}
        isOpen={editing.isOpen}
        onClose={editing.close}
      />
      <LaterDialog
        load={loadAccess}
        kind="account"
        id={sharing.item?.id ?? 0}
        name={sharing.item?.name ?? ''}
        isOpen={sharing.isOpen}
        onClose={sharing.close}
      />
      <Deletion
        kind="account"
        object={own}
        isOpen={asking.isOpen}
        onClose={asking.close}
        onFocusLost={asking.focusNext}
      >
        {itsRules.length > 0 && (
          <>
            <p>{text('mail-account-ask-rules', { count: itsRules.length })}</p>
            <ul className={styles.names}>
              {itsRules.map((rule) => (
                <li key={rule.id} dir="auto">
                  {rule.name}
                </li>
              ))}
            </ul>
          </>
        )}
        {/* The server deletes all of them, and says nothing about the ones that this user cannot see. */}
        {(!myself.user.is_superuser || !rules) && (
          <p>{text(itsRules.length ? 'mail-account-ask-others' : 'mail-account-ask-all')}</p>
        )}
        <p>{text('mail-account-ask-documents')}</p>
        {asking.isOpen && <TurnedOff kind="mail_rules" ids={itsRules.map(({ id }) => id)} />}
      </Deletion>
    </Section>
  );
}

function Rules({ list, accounts }: { list: List<MailRule>; accounts: MailAccount[] | undefined }) {
  const { text } = useLanguage();
  const myself = useMyself();
  const isPhone = useNarrow('phone');
  const reasonsOf = useReasons();
  const editing = useOpen<{ id?: number; first?: RuleFields }>();
  const sharing = useOpen<MailRule>();
  const asking = useDeletion(list);
  const looking = useOpen<MailRule>();
  const daring = useOpen<MailRule>();
  const confirmed = useRef<MailRule | undefined>(undefined);
  const scope = (rule: MailRule) => emptyingOf({ ...ruleFieldsOf(rule), enabled: true });
  const turning = useSwitch({
    change: async (id, enabled) => {
      if (enabled) {
        const seen = confirmed.current;
        confirmed.current = undefined;
        // The list can be old, and the rule can change again while the question is open.
        const current = await readMailRule(id);
        const effect = scope(current);
        if (effect !== 'nothing' && (seen?.id !== id || scope(seen) !== effect)) {
          daring.open(current);
          return { enabled: current.enabled };
        }
      }
      return changeRule(id, enabled);
    },
    loadAgain: loadMailAgain,
    updatedAt: list.dataUpdatedAt,
  });
  const actionOf = ({ action }: MailRule) => (
    <span className={action === actions.delete ? styles.alarm : undefined}>
      {text(actionNames[action as MailAction])}
    </span>
  );
  const { data } = list;
  const mayAdd = may(myself, 'add_mailrule');
  const mayChange = may(myself, 'change_mailrule');
  const accountOf = ({ account }: MailRule) =>
    accounts?.find(({ id }) => id === account)?.name ?? (accounts ? text('private') : '');

  const deedsOf = (rule: MailRule): Deed[] => {
    const { name } = rule;
    const why = reasonsOf(rule);
    return [
      may(myself, 'view_processedmail') && {
        id: 'records',
        text: text('mail-records'),
        label: text('mail-records-of', { name }),
        icon: <MailIcon />,
        run: () => looking.open(rule),
      },
      mayChange && {
        id: 'edit',
        text: text('edit'),
        label: text('label-edit', { name }),
        icon: <EditIcon />,
        reason: why.change,
        run: () => editing.open({ id: rule.id }),
      },
      mayAdd && {
        id: 'copy',
        text: text('mail-copy'),
        label: text('mail-copy-of', { name }),
        icon: <CopyIcon />,
        run: () => editing.open({ first: { ...ruleFieldsOf(rule), name: text('mail-copy-name', { name }) } }),
      },
      mayChange && {
        id: 'share',
        text: text('access'),
        label: text('access-title', { name }),
        icon: <PeopleIcon />,
        reason: why.share,
        run: () => sharing.open(rule),
      },
      may(myself, 'delete_mailrule') && {
        id: 'delete',
        text: text('delete'),
        label: text('label-delete', { name }),
        icon: <TrashIcon />,
        reason: why.delete,
        run: () => asking.open(rule),
      },
    ].filter((deed) => deed !== false);
  };
  const name = (rule: MailRule) => (
    <EntryName
      name={rule.name}
      isDimmed={!turning.isOn(rule)}
      onOpen={mayChange && rule.user_access?.change ? () => editing.open({ id: rule.id }) : undefined}
    >
      {isPhone && (
        <span className={styles.more} dir="auto">
          {accountOf(rule)}
        </span>
      )}
      {isPhone && <span className={styles.more}>{actionOf(rule)}</span>}
      {isPhone && !turning.isOn(rule) && <span className={styles.more}>{text('mail-rule-off')}</span>}
      {turning.isUnknown(rule) && <span className={styles.alarm}>{text('mail-rule-unknown')}</span>}
    </EntryName>
  );
  return (
    <Section
      title={text('mail-rules')}
      stays={asking.stays}
      action={text('new-mail-rule')}
      // A rule without an account cannot be saved.
      onAdd={mayAdd && accounts?.length ? () => editing.open({}) : undefined}
      list={list}
    >
      {data?.length === 0 && (
        <EmptyState title={text('mail-rules-none')}>
          <p>{text(accounts?.length ? 'mail-rules-none-help' : 'mail-rules-need-account')}</p>
        </EmptyState>
      )}
      {data && data.length > 0 && (
        <Table<MailRule>
          label={text('mail-rules')}
          items={data}
          columns={[
            { title: text('name'), cell: name },
            ...(isPhone
              ? []
              : [
                  { title: text('mail-order'), isNumber: true, cell: ({ order }: MailRule) => order },
                  {
                    title: text('mail-account'),
                    cell: (rule: MailRule) => <bdi className={styles.long}>{accountOf(rule)}</bdi>,
                  },
                  { title: text('mail-afterward'), cell: actionOf },
                  {
                    title: text('mail-rule-on'),
                    cell: (rule: MailRule) => (
                      <span className={styles.check}>
                        <LooseCheck
                          label={text('mail-turn-on', { name: rule.name })}
                          value={turning.isOn(rule)}
                          onChange={(isOn) => {
                            confirmed.current = undefined;
                            turning.turn(rule, isOn);
                          }}
                          isDisabled={!mayChange || !rule.user_access?.change}
                        />
                      </span>
                    ),
                  },
                ]),
            {
              title: text('labels-actions'),
              cell: (rule) => <Deeds name={rule.name} deeds={deedsOf(rule)} />,
            },
          ]}
        />
      )}
      <LaterDialog
        load={loadRuleDialog}
        id={editing.item?.id}
        first={editing.item?.first}
        isOpen={editing.isOpen}
        onClose={editing.close}
      />
      <LaterDialog
        load={loadAccess}
        kind="rule"
        id={sharing.item?.id ?? 0}
        name={sharing.item?.name ?? ''}
        isOpen={sharing.isOpen}
        onClose={sharing.close}
      />
      <LaterDialog
        load={loadRecords}
        rule={looking.item?.id ?? 0}
        name={looking.item?.name ?? ''}
        isOpen={looking.isOpen}
        onClose={looking.close}
      />
      <RemovalQuestion
        title={text('mail-turn-on-ask')}
        confirm={text('mail-turn-on-confirm')}
        isOpen={daring.isOpen}
        onClose={daring.close}
        onConfirm={() => {
          daring.close();
          confirmed.current = daring.item;
          if (daring.item) turning.turn(daring.item, true);
        }}
      >
        <p>{text('mail-turn-on-name', { name: daring.item?.name ?? '' })}</p>
        {daring.item && <p dir="auto">{accountOf(daring.item)}</p>}
        <Message kind="alarm">{daring.item && emptyingWords(text, ruleFieldsOf(daring.item))}</Message>
        <p>{text('mail-turn-on-soon')}</p>
      </RemovalQuestion>
      <Deletion
        kind="rule"
        object={asking.item}
        isOpen={asking.isOpen}
        onClose={asking.close}
        onFocusLost={asking.focusNext}
      >
        <p>{text('mail-rule-ask-records')}</p>
        {asking.isOpen && asking.item && <TurnedOff kind="mail_rules" ids={[asking.item.id]} />}
      </Deletion>
    </Section>
  );
}

/** What a dialog is about. It keeps this while it goes away. */
function useOpen<Item>() {
  const [item, setItem] = useState<Item>();
  const [isOpen, setOpen] = useState(false);
  return {
    item,
    isOpen,
    open: (next: Item) => {
      ignoreSecondClick();
      setItem(next);
      setOpen(true);
    },
    close: () => setOpen(false),
  };
}

/** A fast deletion can remove the opener before the dialog gives focus back to it. */
function useDeletion<Item>(list: List<Item>) {
  const asking = useOpen<Item>();
  const stays = useFocusStays('h2, button, a[href], summary');
  const place = useRef(0);
  return {
    ...asking,
    stays,
    open: (item: Item) => {
      place.current = list.data?.indexOf(item) ?? 0;
      asking.open(item);
    },
    focusNext: () => {
      const area = stays.ref.current;
      const rows = area?.querySelectorAll('tbody tr');
      const next = rows?.[Math.min(place.current, rows.length - 1)];
      const start = area?.querySelector<HTMLButtonElement>('header button') ?? area?.querySelector('h2');
      (next?.querySelector<HTMLButtonElement>('button:enabled') ?? start)?.focus();
    },
  };
}

function useFetch() {
  const { language } = useApp();
  const failureText = useFailureText();
  return useMutation({
    mutationFn: ({ id }: MailAccount & { seesNoRule: boolean }) => fetchMails(id),
    onSuccess: (_, { name, seesNoRule }) => {
      const { text } = language.current();
      notify(
        {
          kind: 'good',
          text: text('mail-fetch-started', { name }),
          ...(seesNoRule && { details: text('mail-fetch-no-rule-seen') }),
          link: { to: '/tasks', text: text('title-tasks') },
        },
        { isKept: true },
      );
    },
    onError: (error, { name }) =>
      notify({
        kind: 'alarm',
        text: language.current().text('mail-fetch-failed', { name }),
        details: requestDetails(error, failureText(error)),
      }),
  });
}

function Section({
  title,
  stays,
  action,
  connections,
  onAdd,
  list,
  children,
}: {
  title: string;
  stays: ReturnType<typeof useFocusStays>;
  action: string;
  connections?: ReactNode;
  /** Missing without the right. */
  onAdd: (() => void) | undefined;
  list: List<unknown>;
  children: ReactNode;
}) {
  const { ref, ...focus } = stays;
  return (
    <section className={styles.section} ref={ref} {...focus}>
      <header className={styles.heading}>
        <h2 tabIndex={-1}>{title}</h2>
        {onAdd && (
          <div className={styles.actions}>
            {connections}
            <ActionButton onPress={onAdd}>
              <PlusIcon />
              {action}
            </ActionButton>
          </div>
        )}
      </header>
      {list.error && <Failure error={list.error} onRetry={() => void list.refetch()} />}
      {!list.data && !list.error && <Loading />}
      <div className={styles.area}>{children}</div>
    </section>
  );
}

function EntryName({
  name,
  isDimmed = false,
  onOpen,
  children,
}: {
  name: string;
  isDimmed?: boolean;
  onOpen: (() => void) | undefined;
  children?: ReactNode;
}) {
  return (
    <span className={`${styles.name} ${isDimmed ? styles.dimmed : ''}`}>
      {onOpen ? (
        <RowButton className={styles.open} dir="auto" onClick={onOpen}>
          {name}
        </RowButton>
      ) : (
        <span dir="auto">{name}</span>
      )}
      {children}
    </span>
  );
}

/** The question before an account or a rule goes away, and the way to the server. */
function Deletion({
  kind,
  object,
  isOpen,
  onClose,
  onFocusLost,
  children,
}: {
  kind: MailKind;
  object: { id: number; name: string } | undefined;
  isOpen: boolean;
  onClose: () => void;
  onFocusLost: () => void;
  /** What goes with it, and what stays. */
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const { language } = useApp();
  const queries = useQueryClient();
  const failureText = useFailureText();
  const { id = 0, name = '' } = object ?? {};
  const deletion = useMutation({
    mutationFn: ({ id }: { id: number; name: string }) => deleteMailObject(kind, id),
    onSuccess: (_, { name }) =>
      notify({ kind: 'good', text: language.current().text('label-deleted', { name }) }, { isKept: true }),
    onError: (error) => {
      const { text } = language.current();
      const isUnknown = !(error instanceof RequestError) || isAway(error);
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'labels-delete-open' : 'labels-delete-failed'),
        details: requestDetails(error, failureText(error)),
      });
    },
    onSettled: () => loadMailAgain(queries),
  });
  return (
    <RemovalQuestion
      title={text('labels-ask')}
      confirm={text('delete')}
      isOpen={isOpen}
      isBusy={deletion.isPending}
      onClose={onClose}
      onFocusLost={onFocusLost}
      onConfirm={() => {
        onClose();
        deletion.mutate({ id, name });
      }}
    >
      <p>{text(kind === 'account' ? 'mail-account-ask' : 'mail-rule-ask', { name })}</p>
      {children}
    </RemovalQuestion>
  );
}

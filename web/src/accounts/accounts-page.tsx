import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { type ReactNode, useState } from 'react';
import { pageAddress, signInAddress } from '../address.ts';
import { RequestError } from '../api/client.ts';
import { isAway } from '../api/failure.ts';
import { groupsQuery } from '../api/queries.ts';
import { detailsOf } from '../attributes/kinds.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { EditIcon, PlusIcon, TrashIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { RowButton } from '../parts/row-link.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { Table } from '../parts/table.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './accounts-page.module.css';
import {
  type AccountKind,
  accountsQuery,
  deleteAccount,
  type Group,
  loadAccountsAgain,
  type User,
} from './requests.ts';

const loadUserDialog = async () => (await import('./user-dialog.tsx')).UserDialog;
const loadGroupDialog = async () => (await import('./group-dialog.tsx')).GroupDialog;

interface Account {
  id: number;
  name: string;
}

/** The users and the groups. Somebody can have the right for only one of the lists. */
export function AccountsPage() {
  const { text } = useLanguage();
  const myself = useMyself();
  return (
    <Page title={text('title-users')}>
      {may(myself, 'view_user') && <Users />}
      {may(myself, 'view_group') && <Groups />}
    </Page>
  );
}

const fullName = ({ first_name, last_name }: User) => [first_name, last_name].filter(Boolean).join(' ');

function Users() {
  const { text } = useLanguage();
  const myself = useMyself();
  const isPhone = useNarrow('phone');
  const { data, error, refetch } = useQuery(accountsQuery);
  const seesGroups = may(myself, 'view_group');
  const { data: groups } = useQuery({ ...groupsQuery, enabled: seesGroups });
  const { isEditing, edited, edit, close, asked, isAsking, ask, stopAsking } = useDialogs();

  /** The server refuses it to everybody else. */
  const refusal = ({ is_superuser }: User) =>
    is_superuser && !myself.user.is_superuser ? text('superuser-fixed') : undefined;
  const groupsOf = (user: User): string => {
    if (!groups)
      return seesGroups || !user.groups.length ? '' : text('unknown-groups', { count: user.groups.length });
    return user.groups.flatMap((id) => groups.get(id)?.name ?? []).join(', ');
  };
  const more = (user: User) => [fullName(user), groupsOf(user)].filter(Boolean);
  const name = (user: User) => (
    <Name
      name={user.username}
      isDimmed={!user.is_active}
      onOpen={may(myself, 'change_user') && !refusal(user) ? () => edit(user.id) : undefined}
    >
      {!user.is_active && <span className={styles.mark}>{text('user-inactive')}</span>}
      {user.is_superuser && <span className={styles.mark}>{text('user-superuser')}</span>}
      {isPhone &&
        more(user).map((line) => (
          <span key={line} className={styles.more} dir="auto">
            {line}
          </span>
        ))}
    </Name>
  );
  const actions = (user: User) => (
    <Actions
      name={user.username}
      reason={refusal(user)}
      onEdit={may(myself, 'change_user') && !isPhone ? () => edit(user.id) : undefined}
      onDelete={may(myself, 'delete_user') ? () => ask({ id: user.id, name: user.username }) : undefined}
    />
  );
  const hasActions = may(myself, 'delete_user') || (may(myself, 'change_user') && !isPhone);
  return (
    <Section
      title={text('users')}
      action={text('new-user')}
      onAdd={may(myself, 'add_user') ? () => edit(undefined) : undefined}
      error={error}
      onRetry={() => void refetch()}
    >
      {data ? (
        <Table<User>
          label={text('users')}
          items={data}
          columns={[
            { title: text('account-user-name'), cell: name },
            ...(isPhone
              ? []
              : [
                  {
                    title: text('account-name'),
                    cell: (user: User) => <bdi className={styles.long}>{fullName(user)}</bdi>,
                  },
                  {
                    title: text('access-groups'),
                    cell: (user: User) => <bdi className={styles.long}>{groupsOf(user)}</bdi>,
                  },
                ]),
            ...(hasActions ? [{ title: text('labels-actions'), cell: actions }] : []),
          ]}
        />
      ) : (
        !error && <Loading />
      )}
      <LaterDialog load={loadUserDialog} id={edited} isOpen={isEditing} onClose={close} />
      <Deletion kind="user" account={asked} isOpen={isAsking} onClose={stopAsking}>
        {asked?.id === myself.user.id && <p>{text('user-ask-own')}</p>}
        <p>{text('user-ask-objects')}</p>
      </Deletion>
    </Section>
  );
}

function Groups() {
  const { text } = useLanguage();
  const myself = useMyself();
  const isPhone = useNarrow('phone');
  const { data, error, refetch } = useQuery({ ...groupsQuery, staleTime: 0 });
  const { isEditing, edited, edit, close, asked, isAsking, ask, stopAsking } = useDialogs();
  const mayChange = may(myself, 'change_group');
  const mayDelete = may(myself, 'delete_group');
  const name = ({ id, name }: Group) => <Name name={name} onOpen={mayChange ? () => edit(id) : undefined} />;
  const actions = ({ id, name }: Group) => (
    <Actions
      name={name}
      onEdit={mayChange && !isPhone ? () => edit(id) : undefined}
      onDelete={mayDelete ? () => ask({ id, name }) : undefined}
    />
  );
  return (
    <Section
      title={text('access-groups')}
      action={text('new-group')}
      onAdd={may(myself, 'add_group') ? () => edit(undefined) : undefined}
      error={error}
      onRetry={() => void refetch()}
    >
      {!data && !error && <Loading />}
      {data?.size === 0 && (
        <EmptyState title={text('groups-none')}>
          <p>{text('groups-none-help')}</p>
        </EmptyState>
      )}
      {data && data.size > 0 && (
        <Table<Group>
          label={text('access-groups')}
          items={[...data.values()]}
          columns={[
            { title: text('name'), cell: name },
            ...(mayDelete || (mayChange && !isPhone)
              ? [{ title: text('labels-actions'), cell: actions }]
              : []),
          ]}
        />
      )}
      <LaterDialog load={loadGroupDialog} id={edited} isOpen={isEditing} onClose={close} />
      <Deletion kind="group" account={asked} isOpen={isAsking} onClose={stopAsking}>
        <p>{text('group-ask-users')}</p>
      </Deletion>
    </Section>
  );
}

/** Which account the dialog and the question are about. Both keep it while they go away. */
function useDialogs() {
  const [edited, setEdited] = useState<number>();
  const [isEditing, setEditing] = useState(false);
  const [asked, setAsked] = useState<Account>();
  const [isAsking, setAsking] = useState(false);
  return {
    edited,
    isEditing,
    edit: (id: number | undefined) => {
      setEdited(id);
      setEditing(true);
    },
    close: () => setEditing(false),
    asked,
    isAsking,
    ask: (account: Account) => {
      ignoreSecondClick();
      setAsked(account);
      setAsking(true);
    },
    stopAsking: () => setAsking(false),
  };
}

function Section({
  title,
  action,
  onAdd,
  error,
  onRetry,
  children,
}: {
  title: string;
  action: string;
  /** Missing without the right. */
  onAdd: (() => void) | undefined;
  error: Error | null;
  onRetry: () => void;
  children: ReactNode;
}) {
  return (
    <section className={styles.section}>
      <header className={styles.heading}>
        <h2>{title}</h2>
        {onAdd && (
          <ActionButton onPress={onAdd}>
            <PlusIcon />
            {action}
          </ActionButton>
        )}
      </header>
      {error && <Failure error={error} onRetry={onRetry} />}
      {children}
    </section>
  );
}

function Name({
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

function Actions({
  name,
  reason,
  onEdit,
  onDelete,
}: {
  name: string;
  /** Why this user can do neither with this account. */
  reason?: string | undefined;
  /** Missing without the right, and on a phone. There the name opens the dialog. */
  onEdit: (() => void) | undefined;
  onDelete: (() => void) | undefined;
}) {
  const { text } = useLanguage();
  return (
    <span className={styles.actions}>
      {onEdit && (
        <IconButton
          label={text('label-edit', { name })}
          icon={<EditIcon />}
          reason={reason}
          onPress={onEdit}
        />
      )}
      {onDelete && (
        <IconButton
          label={text('label-delete', { name })}
          icon={<TrashIcon />}
          reason={reason}
          onPress={onDelete}
        />
      )}
    </span>
  );
}

/** The question before an account goes away, and the way to the server. */
function Deletion({
  kind,
  account,
  isOpen,
  onClose,
  children,
}: {
  kind: AccountKind;
  account: Account | undefined;
  isOpen: boolean;
  onClose: () => void;
  /** What else happens with it. */
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const { language } = useApp();
  const queries = useQueryClient();
  const failureText = useFailureText();
  const myself = useMyself();
  const { id = 0, name = '' } = account ?? {};
  const deletion = useMutation({
    mutationFn: ({ id }: Account) => deleteAccount(kind, id),
    onSuccess: async (_, { id, name }) => {
      // The session is over too, and every question would only open the dialog for the sign-in.
      if (kind === 'user' && id === myself.user.id) return location.assign(signInAddress(pageAddress('')));
      notify({ kind: 'good', text: language.current().text('label-deleted', { name }) }, { isKept: true });
      await loadAccountsAgain(queries);
    },
    onError: async (error) => {
      const { text } = language.current();
      const isUnknown = !(error instanceof RequestError) || isAway(error);
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'labels-delete-open' : 'labels-delete-failed'),
        ...(!isUnknown && { details: detailsOf(error) || failureText(error) }),
      });
      await loadAccountsAgain(queries);
    },
  });
  return (
    <RemovalQuestion
      title={text('labels-ask')}
      confirm={text('delete')}
      isOpen={isOpen}
      isBusy={deletion.isPending}
      onClose={onClose}
      onConfirm={() => {
        onClose();
        deletion.mutate({ id, name });
      }}
    >
      <p>{text(kind === 'user' ? 'user-ask' : 'group-ask', { name })}</p>
      {children}
    </RemovalQuestion>
  );
}

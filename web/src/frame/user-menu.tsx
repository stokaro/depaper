import { useState } from 'react';
import { Button, Header } from 'react-aria-components';
import { documentation } from '../address.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { BookIcon, KeyboardIcon, PersonIcon, SettingsIcon, SignOutIcon } from '../parts/icons.tsx';
import { Action, ActionLine, MenuOf } from '../parts/menu.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './user-menu.module.css';

/** The account as the server describes it. #176 makes it possible to change it. */
function AccountDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const fullName = [user.first_name, user.last_name].filter(Boolean).join(' ');
  return (
    <Dialog
      title={text('account')}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <ActionButton main onPress={onClose}>
          {text('close')}
        </ActionButton>
      }
    >
      <dl className={styles.facts}>
        <dt>{text('account-user-name')}</dt>
        <dd>{user.username}</dd>
        {fullName && (
          <>
            <dt>{text('account-name')}</dt>
            <dd>{fullName}</dd>
          </>
        )}
        <dt>{text('account-kind')}</dt>
        <dd>{text(user.is_superuser ? 'account-administrator' : 'account-user')}</dd>
      </dl>
      <p>{text('account-planned')}</p>
    </Dialog>
  );
}

const keys: { keys: MessageId; meaning: MessageId }[] = [
  { keys: 'key-tab', meaning: 'key-tab-meaning' },
  { keys: 'key-enter', meaning: 'key-enter-meaning' },
  { keys: 'key-arrows', meaning: 'key-arrows-meaning' },
  { keys: 'key-escape', meaning: 'key-escape-meaning' },
  { keys: 'key-f6', meaning: 'key-f6-meaning' },
];

/** The keys that work everywhere. #150 adds the ones of the single pages. */
function KeyboardDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  return (
    <Dialog
      title={text('keyboard')}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <ActionButton main onPress={onClose}>
          {text('close')}
        </ActionButton>
      }
    >
      <dl className={styles.facts}>
        {keys.map((entry) => (
          <div key={entry.keys}>
            <dt>
              <kbd>{text(entry.keys as 'key-tab')}</kbd>
            </dt>
            <dd>{text(entry.meaning as 'key-tab-meaning')}</dd>
          </div>
        ))}
      </dl>
    </Dialog>
  );
}

export function UserMenu() {
  const { text } = useLanguage();
  const { failure } = useApp();
  const myself = useMyself();
  const [dialog, setDialog] = useState<'account' | 'keyboard'>();
  const { username, first_name } = myself.user;
  const name = first_name || username;
  const close = () => setDialog(undefined);
  return (
    <>
      <MenuOf
        aria-label={text('user-menu')}
        button={
          <Button
            className={styles.button ?? ''}
            aria-label={name ? text('user-menu-of', { name }) : text('user-menu')}
          >
            <PersonIcon />
            <span className={styles.name}>{name}</span>
          </Button>
        }
        before={
          name && <Header className={styles.header ?? ''}>{text('signed-in-as', { name: username })}</Header>
        }
      >
        {!failure && (
          <Action icon={<PersonIcon />} onAction={() => setDialog('account')}>
            {text('account')}
          </Action>
        )}
        {may(myself, 'change_uisettings') && (
          <Action icon={<SettingsIcon />} href="/settings">
            {text('title-settings')}
          </Action>
        )}
        <Action icon={<KeyboardIcon />} onAction={() => setDialog('keyboard')}>
          {text('keyboard')}
        </Action>
        <Action icon={<BookIcon />} href={documentation} target="_blank" rel="noreferrer">
          {text('documentation')}
        </Action>
        <ActionLine />
        {/* The server ends the session, so this is no page of the interface. */}
        <Action icon={<SignOutIcon />} href="/accounts/logout/" routerOptions={{ leaves: true }}>
          {text('sign-out')}
        </Action>
      </MenuOf>
      <AccountDialog isOpen={dialog === 'account'} onClose={close} />
      <KeyboardDialog isOpen={dialog === 'keyboard'} onClose={close} />
    </>
  );
}

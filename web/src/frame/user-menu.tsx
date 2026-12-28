import { useState } from 'react';
import { Button, Header } from 'react-aria-components';
import { documentation } from '../address.ts';
import { may } from '../pages/table.ts';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Action, ActionLine, MenuOf } from '../parts/menu.tsx';
import {
  BookIcon,
  KeyboardIcon,
  LanguageIcon,
  PersonIcon,
  ServerIcon,
  SettingsIcon,
  SignOutIcon,
} from '../parts/start-icons.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { loadStatusDialog, mayWatch } from '../system/access.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './user-menu.module.css';

const loadProfile = async () => (await import('../profile/profile-dialog.tsx')).ProfileDialog;
const loadLanguage = async () => (await import('../preferences/language-dialog.tsx')).LanguageDialog;

export function UserMenu({ onKeyboard }: { onKeyboard: () => void }) {
  const { text } = useLanguage();
  const { failure } = useApp();
  const myself = useMyself();
  const [dialog, setDialog] = useState<'account' | 'language' | 'server'>();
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
            <bdi className={styles.name}>{name}</bdi>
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
        {/* It is on the settings page too, but not everybody who watches the server has that page. */}
        {mayWatch(myself) && (
          <Action icon={<ServerIcon />} onAction={() => setDialog('server')}>
            {text('server-state')}
          </Action>
        )}
        <Action icon={<LanguageIcon />} onAction={() => setDialog('language')}>
          {text('language-and-dates')}
        </Action>
        <Action icon={<KeyboardIcon />} onAction={onKeyboard}>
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
      <LaterDialog load={loadProfile} isOpen={dialog === 'account'} onClose={close} />
      <LaterDialog load={loadLanguage} isOpen={dialog === 'language'} onClose={close} />
      {mayWatch(myself) && (
        <LaterDialog load={loadStatusDialog} isOpen={dialog === 'server'} onClose={close} />
      )}
    </>
  );
}

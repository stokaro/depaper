import { useState } from 'react';
import { Button, Header } from 'react-aria-components';
import { documentation } from '../address.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import {
  BookIcon,
  KeyboardIcon,
  LanguageIcon,
  PersonIcon,
  SettingsIcon,
  SignOutIcon,
} from '../parts/icons.tsx';
import { Action, ActionLine, MenuOf } from '../parts/menu.tsx';
import { LanguageFields } from '../preferences/language-fields.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useApp, useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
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

function LanguageDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { text } = useLanguage();
  const save = useSaveOnTheSide();
  const formats = useFormats();
  const [now] = useState(Date.now);
  const values = {
    language: usePreference('language'),
    'date_display.date_locale': usePreference('date_display.date_locale'),
    'date_display.date_format': usePreference('date_display.date_format'),
  };
  return (
    <Dialog
      title={text('language-and-dates')}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <ActionButton main onPress={onClose}>
          {text('close')}
        </ActionButton>
      }
    >
      <LanguageFields values={values} onChange={save} />
      <p>
        {text('format-examples', {
          date: formats.dayOf(now),
          time: formats.time(now),
          number: formats.number(12345.6),
          size: formats.fileSize(1024 ** 2 * 1.5),
        })}
      </p>
    </Dialog>
  );
}

export function UserMenu({ onKeyboard }: { onKeyboard: () => void }) {
  const { text } = useLanguage();
  const { failure } = useApp();
  const myself = useMyself();
  const [dialog, setDialog] = useState<'account' | 'language'>();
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
      <AccountDialog isOpen={dialog === 'account'} onClose={close} />
      <LanguageDialog isOpen={dialog === 'language'} onClose={close} />
    </>
  );
}

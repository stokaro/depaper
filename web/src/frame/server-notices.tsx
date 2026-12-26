import { useEffect, useState, useSyncExternalStore } from 'react';
import { pageAddress } from '../address.ts';
import {
  askNow,
  failingParts,
  hasLostChange,
  serverState,
  subscribeToFailingParts,
  subscribeToServer,
} from '../api/server-state.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { Message } from '../parts/message.tsx';
import { useApp } from '../start/app.tsx';
import { checkSession } from '../start/watch.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './server-notices.module.css';

const isAboutImports = (address: string) => address.includes('/api/tasks/');

/** Stands above the page while the server does not answer, or while a part of the page does not load. */
export function AwayNotice() {
  const { text } = useLanguage();
  const isAway = useSyncExternalStore(subscribeToServer, serverState) === 'away';
  const failing = useSyncExternalStore(subscribeToFailingParts, failingParts);
  if (!isAway && !failing.length) return null;
  const part = failing.every(isAboutImports) ? 'imports-away' : 'part-away';
  return (
    <div className={styles.away}>
      <Message
        kind={isAway ? 'alarm' : 'info'}
        actions={<ActionButton onPress={askNow}>{text('try-now')}</ActionButton>}
      >
        <p>{text(isAway ? 'server-away' : part)}</p>
      </Message>
    </div>
  );
}

const signInAddress = (next: string) => pageAddress(`accounts/login/?next=${encodeURIComponent(next)}`);

/**
 * Appears when the session is over. The page behind it stays as it is, with
 * everything that the user has typed, and the sign-in opens in a window of its
 * own. When the user comes back, the interface looks for the new session.
 */
export function SignedOutDialog() {
  const { text } = useLanguage();
  const app = useApp();
  const state = useSyncExternalStore(subscribeToServer, serverState);
  const isUnsaved = useSyncExternalStore(subscribeToServer, hasLostChange);
  const { uploads } = app;
  const hasTransfers = useSyncExternalStore(uploads.subscribe, () => uploads.hasTransfers());
  const isSignedOut = state === 'signed-out';

  useEffect(() => {
    if (!isSignedOut) return;
    const check = () => {
      if (!document.hidden) checkSession(app);
    };
    window.addEventListener('focus', check);
    document.addEventListener('visibilitychange', check);
    return () => {
      window.removeEventListener('focus', check);
      document.removeEventListener('visibilitychange', check);
    };
  }, [isSignedOut, app]);

  const [isRefused, setIsRefused] = useState(false);
  const leave = () => location.assign(signInAddress(`${location.pathname}${location.search}`));
  const signInHere = signInAddress(pageAddress('signed-in'));
  // A browser can refuse a new window, but not a link that the user follows.
  const signIn = () =>
    setIsRefused(!window.open(signInHere, 'depaper-sign-in', 'popup,width=520,height=720'));

  return (
    <Dialog
      isAlert
      title={text('signed-out')}
      isOpen={isSignedOut}
      actions={
        <>
          <ActionButton main onPress={signIn}>
            {text('sign-in')}
          </ActionButton>
          <ActionButton onPress={leave}>{text('leave-page')}</ActionButton>
        </>
      }
    >
      <p>{text('signed-out-reason')}</p>
      <p>{text(isUnsaved ? 'signed-out-unsaved' : 'signed-out-help')}</p>
      {hasTransfers && <p>{text('signed-out-uploads')}</p>}
      {isRefused && (
        <p role="alert">
          {text('sign-in-refused')}{' '}
          <a href={signInHere} target="_blank" rel="noreferrer">
            {text('sign-in-new-tab')}
          </a>
        </p>
      )}
    </Dialog>
  );
}

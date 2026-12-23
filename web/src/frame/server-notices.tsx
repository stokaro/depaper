import { useEffect, useSyncExternalStore } from 'react';
import { pageAddress } from '../address.ts';
import { askNow, serverState, subscribeToServer } from '../api/server-state.ts';
import { ActionButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { Message } from '../parts/message.tsx';
import { useApp } from '../start/app.tsx';
import { checkSession } from '../start/watch.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './server-notices.module.css';

/** Stands above the page while the server does not answer. */
export function AwayNotice() {
  const { text } = useLanguage();
  const state = useSyncExternalStore(subscribeToServer, serverState);
  if (state !== 'away') return null;
  return (
    <div className={styles.away}>
      <Message kind="alarm" actions={<ActionButton onPress={askNow}>{text('try-now')}</ActionButton>}>
        <p>{text('server-away')}</p>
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

  const leave = () => location.assign(signInAddress(`${location.pathname}${location.search}`));
  const signIn = () => {
    const address = signInAddress(pageAddress('signed-in'));
    // A browser can refuse a new window. The user then signs in here.
    if (!window.open(address, 'depaper-sign-in', 'popup,width=520,height=720')) leave();
  };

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
      <p>{text('signed-out-help')}</p>
    </Dialog>
  );
}

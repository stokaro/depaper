import { useSyncExternalStore } from 'react';
import {
  Button,
  UNSTABLE_Toast as Toast,
  UNSTABLE_ToastContent as ToastContent,
  UNSTABLE_ToastRegion as ToastRegion,
} from 'react-aria-components';
import { CrossIcon } from '../parts/start-icons.tsx';
import { useLanguage } from '../text/language.tsx';
import { NoticeContent } from './notice.tsx';
import styles from './popups.module.css';
import { popups } from './store.ts';

/** The newest notices above the page. The time stops while the pointer or the focus is on them. */
export function Popups() {
  const { text } = useLanguage();
  const hasPopups = useSyncExternalStore(
    (listener) => popups.subscribe(listener),
    () => popups.visibleToasts.length > 0,
  );
  // F6 finds only a region that begins with a message in it.
  if (!hasPopups) return null;
  return (
    <ToastRegion queue={popups} aria-label={text('popups')} className={styles.region ?? ''}>
      {({ toast }) => (
        <Toast toast={toast} className={styles.popup ?? ''}>
          <ToastContent className={styles.content ?? ''}>
            <NoticeContent notice={toast.content} isPopup />
          </ToastContent>
          <Button slot="close" aria-label={text('close')} className={styles.close ?? ''}>
            <CrossIcon />
          </Button>
          {toast.timeout && (
            <div
              className={styles.lifetime}
              aria-hidden="true"
              style={{ animationDuration: `${toast.timeout}ms` }}
            />
          )}
        </Toast>
      )}
    </ToastRegion>
  );
}

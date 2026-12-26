import { useSyncExternalStore } from 'react';
import { Text } from 'react-aria-components';
import { Link } from 'react-router';
import { ActionButton } from '../parts/button.tsx';
import { AlarmIcon, CheckIcon, InfoIcon } from '../parts/icons.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './notice.module.css';
import type { Notice } from './store.ts';

const icons = { good: CheckIcon, info: InfoIcon, alarm: AlarmIcon };

const never = () => () => {};

/** The text of a notice, the same in a popup and in the list. */
export function NoticeContent({ notice, isPopup = false }: { notice: Notice; isPopup?: boolean }) {
  const { kind, details, link, undo, live } = notice;
  const words = useSyncExternalStore(live?.subscribe ?? never, live?.current ?? (() => notice.text));
  const { text } = useLanguage();
  const Icon = icons[kind];
  return (
    <div className={`${styles.notice} ${styles[kind]}`}>
      <Icon />
      <div className={styles.text}>
        {/* The popup takes its name from here. */}
        {isPopup ? (
          <Text slot="title" elementType="p">
            {words}
          </Text>
        ) : (
          <p>{words}</p>
        )}
        {link && <Link to={link.to}>{link.text}</Link>}
        {undo && <ActionButton onPress={undo.run}>{undo.text}</ActionButton>}
        {details && (
          <details>
            <summary>{text('notice-details')}</summary>
            <p>
              <bdi>{details}</bdi>
            </p>
          </details>
        )}
      </div>
    </div>
  );
}

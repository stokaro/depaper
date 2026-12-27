import { useSyncExternalStore } from 'react';
import { Text, VisuallyHidden } from 'react-aria-components';
import { Link } from 'react-router';
import { ActionButton } from '../parts/button.tsx';
import { CopyButton } from '../parts/copy-button.tsx';
import { AlarmIcon, CheckIcon, InfoIcon } from '../parts/start-icons.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './notice.module.css';
import type { Notice } from './store.ts';

const icons = { good: CheckIcon, info: InfoIcon, alarm: AlarmIcon };

const never = () => () => {};
const nothing = () => '';
const detailLimit = 200;

/** The text of a notice, the same in a popup and in the list. */
export function NoticeContent({ notice, isPopup = false }: { notice: Notice; isPopup?: boolean }) {
  const { kind, details, link, undo, live } = notice;
  const detailCharacters = kind === 'alarm' && details ? Array.from(details) : undefined;
  const preview =
    detailCharacters && detailCharacters.length > detailLimit
      ? `${detailCharacters.slice(0, detailLimit).join('')}…`
      : details;
  const words = useSyncExternalStore(live?.subscribe ?? never, live?.current ?? (() => notice.text));
  const spoken = useSyncExternalStore(live?.subscribe ?? never, live?.spoken ?? nothing);
  const { text } = useLanguage();
  const Icon = icons[kind];
  return (
    <div className={`${styles.notice} ${styles[kind]}`}>
      <Icon />
      <div className={styles.text}>
        {/* The popup takes its name from here. */}
        {isPopup ? (
          <Text slot="title" elementType="p">
            {/* The popup is read as a whole when it comes, and not at each change. */}
            {live ? <span aria-live="off">{words}</span> : words}
          </Text>
        ) : (
          <p>{words}</p>
        )}
        {isPopup && live && (
          <VisuallyHidden>
            <span role="status">{spoken}</span>
          </VisuallyHidden>
        )}
        {link && !(isPopup && undo) && <Link to={link.to}>{link.text}</Link>}
        {undo && <ActionButton onPress={undo.run}>{undo.text}</ActionButton>}
        {details && (
          <details>
            <summary>{text('notice-details')}</summary>
            <p>
              <bdi>{preview}</bdi>
            </p>
            {kind === 'alarm' && <CopyButton name={text('notice-details')} value={details} />}
          </details>
        )}
      </div>
    </div>
  );
}

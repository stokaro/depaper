import { Text } from 'react-aria-components';
import { Link } from 'react-router';
import { AlarmIcon, CheckIcon, InfoIcon } from '../parts/icons.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './notice.module.css';
import type { Notice } from './store.ts';

const icons = { good: CheckIcon, info: InfoIcon, alarm: AlarmIcon };

/** The text of a notice, the same in a popup and in the list. */
export function NoticeContent({ notice, isPopup = false }: { notice: Notice; isPopup?: boolean }) {
  const { kind, text: words, details, link } = notice;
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

import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import { Button, Dialog, DialogTrigger, Heading, Popover } from 'react-aria-components';
import { NoticeContent } from '../notices/notice.tsx';
import {
  type KeptNotice,
  keptNotices,
  removeNotice,
  showNotices,
  subscribeToNotices,
} from '../notices/store.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { BellIcon, CrossIcon } from '../parts/icons.tsx';
import { useLanguage } from '../text/language.tsx';
import styles from './bell.module.css';

/** The time since a moment in words. It changes while somebody looks at it. */
function Since({ time }: { time: number }) {
  const { text, code } = useLanguage();
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 20_000);
    return () => clearInterval(timer);
  }, []);
  const minutes = Math.floor((now - time) / 60_000);
  const format = new Intl.RelativeTimeFormat(code, { numeric: 'auto' });
  const words =
    minutes < 1
      ? text('just-now')
      : minutes < 60
        ? format.format(-minutes, 'minute')
        : format.format(-Math.floor(minutes / 60), 'hour');
  return <time dateTime={new Date(time).toISOString()}>{words}</time>;
}

/** How many notices the list shows at first, and with each step more. Thousands of them would open slowly. */
const step = 50;

/** The notices that the user can come back to: failures, and results of longer work. */
export function Bell() {
  const { text } = useLanguage();
  const notices = useSyncExternalStore(subscribeToNotices, keptNotices);
  const unseen = notices.filter(({ isSeen }) => !isSeen);
  const list = useRef<HTMLElement>(null);
  const [limit, setLimit] = useState(step);
  const hidden = notices.length - limit;
  // The results of a large folder must not bury a problem.
  const isAlarm = ({ kind }: KeptNotice) => kind === 'alarm';
  const sorted = [...notices.filter(isAlarm), ...notices.filter((notice) => !isAlarm(notice))];
  // The pressed button goes away with its notice. The focus must not get lost.
  const remove = (id?: number) => {
    removeNotice(id);
    list.current?.focus();
  };
  const hasAlarm = unseen.some(isAlarm);
  return (
    <DialogTrigger
      onOpenChange={(isOpen) => {
        showNotices(isOpen);
        setLimit(step);
      }}
    >
      <Button
        className={styles.bell ?? ''}
        aria-label={unseen.length ? text('notices-new', { count: unseen.length }) : text('notices')}
      >
        <BellIcon />
        {unseen.length > 0 && (
          <span className={`${styles.count} ${hasAlarm ? styles.alarm : ''}`}>
            {unseen.length > 99 ? '99+' : unseen.length}
          </span>
        )}
      </Button>
      <Popover className={styles.popover} placement="bottom end">
        <Dialog ref={list} className={styles.dialog ?? ''}>
          <header className={styles.header}>
            <Heading slot="title">{text('notices')}</Heading>
            {notices.length > 0 && (
              <ActionButton onPress={() => remove()}>{text('notices-remove-all')}</ActionButton>
            )}
          </header>
          {notices.length === 0 && <p className={styles.none}>{text('notices-none')}</p>}
          <ul className={styles.list}>
            {sorted.slice(0, limit).map((notice) => (
              <li key={notice.id}>
                <NoticeContent notice={notice} />
                <IconButton
                  label={text('notice-remove')}
                  icon={<CrossIcon />}
                  onPress={() => remove(notice.id)}
                />
                <p className={styles.time}>
                  <Since time={notice.time} />
                </p>
              </li>
            ))}
          </ul>
          {hidden > 0 && (
            <footer className={styles.more}>
              <ActionButton
                onPress={() => {
                  setLimit(limit + step);
                  // The button goes away when nothing is hidden any more.
                  if (hidden <= step) list.current?.focus();
                }}
              >
                {text('notices-more', { count: Math.min(hidden, step) })}
              </ActionButton>
            </footer>
          )}
        </Dialog>
      </Popover>
    </DialogTrigger>
  );
}

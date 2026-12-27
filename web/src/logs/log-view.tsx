import { useQuery } from '@tanstack/react-query';
import { memo, type UIEvent, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { ActionButton } from '../parts/button.tsx';
import { DownIcon } from '../parts/icons.tsx';
import { Loading } from '../parts/loading.tsx';
import { EmptyState, Failure } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import { fileOf } from './address.ts';
import { type Lines, type Message, messagesIn, withNews } from './lines.ts';
import styles from './log-view.module.css';
import { linesQuery } from './requests.ts';

/** Pixels. Less than one line below the edge still counts as the end. */
const nearEnd = 16;

/** The server writes the messages in English, in every language of the page. */
const Entry = memo(function Entry({ text, level }: { text: string; level: Message['level'] }) {
  return (
    <div className={level && styles[level]} lang="en" dir="ltr" translate="no">
      {text}
    </div>
  );
});

/**
 * The lines of one file. At the end, the view follows the new ones. Whoever scrolls up reads something, so
 * nothing moves then: the page keeps these lines, and puts the new ones behind them only when they come in sight.
 */
export function LogView({
  name,
  limit,
  pause,
}: {
  name: string;
  limit: number;
  /** Milliseconds between two questions. */
  pause: number | false;
}) {
  const { text } = useLanguage();
  const { data, error, refetch } = useQuery({ ...linesQuery(name, limit), refetchInterval: pause });
  const [held, setHeld] = useState<Lines>();
  const shown = held ?? data;
  const messages = useMemo(() => (shown ? messagesIn(shown) : []), [shown]);
  const area = useRef<HTMLElement>(null);
  const position = useRef(0);
  const isFollowing = !held;
  // `messages` is what makes the area longer.
  useLayoutEffect(() => {
    if (isFollowing && messages.length) area.current?.scrollTo({ top: area.current.scrollHeight });
  }, [isFollowing, messages]);

  const look = ({ currentTarget: { scrollTop, scrollHeight, clientHeight } }: UIEvent) => {
    const isUp = scrollTop < position.current;
    position.current = scrollTop;
    if (scrollHeight - clientHeight - scrollTop < nearEnd) {
      const next = held && data ? withNews(held, data) : undefined;
      setHeld(next === held ? undefined : next);
    } else if (isUp) setHeld((before) => before ?? data);
  };
  const toEnd = () => {
    setHeld(undefined);
    // The button goes away.
    area.current?.focus();
  };

  return (
    <>
      {!shown && !error && <Loading />}
      {shown?.lines.length === 0 && <EmptyState title={text('logs-file-empty')} />}
      {messages.length > 0 && (
        <div className={styles.frame}>
          <section
            ref={area}
            className={styles.area}
            aria-label={text('logs-lines', { name: fileOf(name) })}
            // biome-ignore lint/a11y/noNoninteractiveTabindex: without it, the keyboard cannot scroll in every browser
            tabIndex={0}
            onScroll={look}
          >
            {messages.map(({ id, level, text: words }) =>
              words === null ? (
                <p key={id} className={styles.gap}>
                  {text('logs-gap')}
                </p>
              ) : (
                <Entry key={id} level={level} text={words} />
              ),
            )}
          </section>
          {!isFollowing && (
            <div className={styles.toEnd}>
              <ActionButton main onPress={toEnd}>
                <DownIcon />
                {text('logs-to-end')}
              </ActionButton>
            </div>
          )}
        </div>
      )}
      {/* Above the lines, it would move them while somebody reads. */}
      {error && <Failure error={error} onRetry={() => void refetch()} />}
    </>
  );
}

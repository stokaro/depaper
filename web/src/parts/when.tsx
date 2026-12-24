import { useEffect, useState } from 'react';
import { Button } from 'react-aria-components';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { Hint } from './hint.tsx';
import styles from './when.module.css';

/**
 * A recent time in words, such as "3 days ago", and an older one as a day. The pointer and the focus show the
 * exact time, and a press writes it into the page, because a finger has no pointer.
 */
export function When({ time }: { time: string | number }) {
  const { text } = useLanguage();
  const formats = useFormats();
  const [now, setNow] = useState(Date.now);
  const [isExact, setExact] = useState(false);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 20_000);
    return () => clearInterval(timer);
  }, []);
  const exact = formats.time(time);
  const words = formats.ago(time, now) ?? formats.dayOf(time);
  return (
    <Hint text={exact} isOff={isExact}>
      <Button
        className={styles.when}
        aria-label={isExact ? exact : text('time-in-words', { words, time: exact })}
        onPress={() => setExact(!isExact)}
      >
        <time dateTime={new Date(time).toISOString()}>{isExact ? exact : words}</time>
      </Button>
    </Hint>
  );
}

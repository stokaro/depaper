import { useEffect, useState } from 'react';
import { useLanguage } from '../text/language.tsx';

/** Milliseconds. After this time, somebody who waits wants to know that nothing is broken here. */
const usualWait = 10_000;

/** Whether the user has waited for longer than usual. */
export function useIsLong(isWaiting: boolean, time = usualWait): boolean {
  const [isLong, setLong] = useState(false);
  useEffect(() => {
    if (!isWaiting) return;
    const timer = setTimeout(() => setLong(true), time);
    return () => {
      clearTimeout(timer);
      setLong(false);
    };
  }, [isWaiting, time]);
  return isLong;
}

/** The class is in base.css, because index.html shows the same text before any script. */
export function Loading() {
  const { text } = useLanguage();
  const isLong = useIsLong(true);
  return (
    <p className="loading" role="status">
      {text('loading')}
      {isLong && ` – ${text('loading-long')}`}
    </p>
  );
}

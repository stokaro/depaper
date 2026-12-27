import { useSyncExternalStore } from 'react';

const subscribe = (listener: () => void) => {
  document.addEventListener('visibilitychange', listener);
  return () => document.removeEventListener('visibilitychange', listener);
};

/** Whether somebody can see the page. A tab in the background does not have to ask for anything new. */
export const useInSight = (): boolean => useSyncExternalStore(subscribe, () => !document.hidden);

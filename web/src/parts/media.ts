import { useSyncExternalStore } from 'react';

const narrow = window.matchMedia('(width < 48rem)');

/** True on a phone and in a narrow window. The same limit is in the style sheets. */
export function useNarrow(): boolean {
  return useSyncExternalStore(
    (changed) => {
      narrow.addEventListener('change', changed);
      return () => narrow.removeEventListener('change', changed);
    },
    () => narrow.matches,
  );
}

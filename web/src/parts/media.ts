import { useSyncExternalStore } from 'react';

/** The limits of the layout. The same ones are in the style sheets. */
const limits = {
  /** A phone: the tabs stand above the page, and the list has two lines for a document. */
  phone: window.matchMedia('(width < 48rem)'),
  /** Also a tablet and half of a screen: the fields and the preview have no room beside each other. */
  tablet: window.matchMedia('(width < 64rem)'),
};

/** True if the window is not wider than this device. */
export function useNarrow(device: keyof typeof limits): boolean {
  const limit = limits[device];
  return useSyncExternalStore(
    (changed) => {
      limit.addEventListener('change', changed);
      return () => limit.removeEventListener('change', changed);
    },
    () => limit.matches,
  );
}

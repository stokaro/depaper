import { useSyncExternalStore } from 'react';

/** The limits of the layout. The same ones are in the style sheets. */
const limits = {
  /** A small phone: a row of a table needs a second line for its buttons. */
  small: window.matchMedia('(width < 24rem)'),
  /** A phone: the list has two lines for a document. */
  phone: window.matchMedia('(width < 48rem)'),
  /** Also a window without the height for a part that scrolls alone, for example with a keyboard on the screen. */
  low: window.matchMedia('(width < 48rem) or (height < 36rem)'),
  /** Also a tablet and half of a screen: the navigation opens above the page. */
  tablet: window.matchMedia('(width < 64rem)'),
  /** Also a small laptop: next to the navigation, the fields and the preview have no room beside each other. */
  laptop: window.matchMedia('(width < 72rem)'),
  /** The list has room for the filters in use and one button for the others. */
  compactList: window.matchMedia('(width < 80rem)'),
};

/** True if the window has no more room than this device. */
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

/** False on a phone, where the focus in a text field opens a keyboard that covers half of the page. */
export const hasMouse = (): boolean => window.matchMedia('(pointer: fine)').matches;

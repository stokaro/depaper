import { type ReactNode, useLayoutEffect, useRef } from 'react';
import styles from './tabs.module.css';

/** Pixels of the next part that stay visible beside the open one, so that everybody sees that there are more. */
const besides = 40;

/**
 * The parts of a page as the tabs of a folder. Each one is a link, because each part has an address. The link
 * of the open part has `aria-current="page"`, as `NavLink` gives it.
 *
 * On a phone, they stand in one line that scrolls sideways, and the open one is always visible.
 */
export function Tabs({ label, children }: { label: string; children: ReactNode }) {
  const line = useRef<HTMLElement>(null);
  const shown = useRef<string | null>(undefined);
  useLayoutEffect(() => {
    const element = line.current;
    const open = element?.querySelector<HTMLElement>('[aria-current="page"]');
    // Somebody can scroll to the others while the page draws itself again, for example with a new number.
    if (!element || !open || shown.current === open.getAttribute('href')) return;
    shown.current = open.getAttribute('href');
    const [all, one] = [element.getBoundingClientRect(), open.getBoundingClientRect()];
    if (one.left < all.left + besides) element.scrollLeft += one.left - all.left - besides;
    else if (one.right > all.right - besides) element.scrollLeft += one.right - all.right + besides;
  });
  return (
    // Firefox stops with Tab at each area that scrolls. The links take the keyboard here.
    <nav ref={line} className={styles.tabs} aria-label={label} tabIndex={-1}>
      {children}
    </nav>
  );
}

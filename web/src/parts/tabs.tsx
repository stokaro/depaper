import { type ReactNode, useLayoutEffect, useRef } from 'react';
import styles from './tabs.module.css';

/** Pixels of the next part that stay visible beside the open one, so that everybody sees that there are more. */
const besides = 40;

function showOpen(element: HTMLElement) {
  // During a keyboard step or a turn of the phone, keep the focus in sight even on a different link.
  const open =
    element.querySelector<HTMLElement>('a:focus') ??
    element.querySelector<HTMLElement>('[aria-current="page"]');
  if (!open) return;
  const [all, one] = [element.getBoundingClientRect(), open.getBoundingClientRect()];
  const margin = Math.min(besides, Math.max(0, (all.width - one.width) / 2));
  if (one.left < all.left + margin) element.scrollLeft += one.left - all.left - margin;
  else if (one.right > all.right - margin) element.scrollLeft += one.right - all.right + margin;
}

/**
 * The parts of a page as the tabs of a folder. Each one is a link, because each part has an address. The link
 * of the open part has `aria-current="page"`, as `NavLink` gives it.
 *
 * On a phone, they stand in one line that scrolls sideways, and the open one is always visible.
 */
export function Tabs({ label, children }: { label: string; children: ReactNode }) {
  const line = useRef<HTMLElement>(null);
  const shown = useRef<string | null>(undefined);
  const position = useRef(0);
  useLayoutEffect(() => {
    const element = line.current;
    const open = element?.querySelector<HTMLElement>('[aria-current="page"]');
    // Somebody can scroll to the others while the page draws itself again, for example with a new number.
    if (!element || !open) return;
    if (shown.current === open.getAttribute('href') && position.current !== element.scrollLeft) return;
    shown.current = open.getAttribute('href');
    showOpen(element);
    position.current = element.scrollLeft;
  });
  useLayoutEffect(() => {
    const element = line.current;
    if (!element) return;
    let width = element.clientWidth;
    const watch = new ResizeObserver(() => {
      if (width === element.clientWidth) return;
      width = element.clientWidth;
      showOpen(element);
      position.current = element.scrollLeft;
    });
    watch.observe(element);
    return () => watch.disconnect();
  }, []);
  return (
    // Firefox stops with Tab at each area that scrolls. The links take the keyboard here.
    <nav
      ref={line}
      className={styles.tabs}
      aria-label={label}
      tabIndex={-1}
      onClickCapture={(event) => {
        // WebKit can focus the navigation instead of the link. A dialog about
        // unsaved changes must return to the link. Wait until after the tap.
        if (document.activeElement === event.currentTarget && event.target instanceof Element) {
          event.target.closest('a')?.focus({ preventScroll: true });
        }
      }}
      onFocus={(event) => {
        // A tap can focus the navigation before the click. Do not move the link under the finger.
        if (event.target.matches('a:focus-visible')) showOpen(event.currentTarget);
      }}
    >
      {children}
    </nav>
  );
}

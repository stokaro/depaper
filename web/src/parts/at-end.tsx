import { createContext, type ReactNode, useContext } from 'react';
import { createPortal } from 'react-dom';
import { useLanguage } from '../text/language.tsx';
import styles from './at-end.module.css';
import type { useFocusStays } from './focus.ts';

/** The row below the page. The frame has it. */
export const EndPlace = createContext<HTMLElement | null>(null);

/**
 * The buttons to save, with what the last save did above them. They stand below the area that scrolls and not over
 * it. So they never cover the field with the focus, whatever their height is: Safari does not use `scroll-margin`
 * when a field gets the focus.
 */
export function AtEnd({
  messages,
  children,
  isInert = false,
  stays,
}: {
  messages: ReactNode;
  children: ReactNode;
  isInert?: boolean;
  /** For buttons that go away. */
  stays?: ReturnType<typeof useFocusStays>;
}) {
  const { text } = useLanguage();
  const place = useContext(EndPlace);
  return (
    place &&
    createPortal(
      <section {...stays} className={styles.end} aria-label={text('save')} inert={isInert}>
        {/* Firefox stops with Tab at each area that scrolls. */}
        <div className={styles.messages} tabIndex={-1}>
          {messages}
        </div>
        {children}
      </section>,
      place,
    )
  );
}

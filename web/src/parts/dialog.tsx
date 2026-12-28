import { type MouseEvent, type ReactNode, useEffect, useRef, useState } from 'react';
import { Dialog as AriaDialog, Heading, Modal, ModalOverlay } from 'react-aria-components';
import styles from './dialog.module.css';
import { focusContent } from './focus.ts';
import { findLostFocus } from './lost-focus.ts';

interface DialogProps {
  title: string;
  children: ReactNode;
  /** The buttons at the end, the main one first. */
  actions: ReactNode;
  /** A long explanation scrolls on its own above the buttons. */
  note?: ReactNode;
  isOpen: boolean;
  /** Without it, Escape and a click beside the dialog do nothing. */
  onClose?: (() => void) | undefined;
  /** The user enters something. A click beside the dialog must not lose it, so only Escape and a button close it. */
  isForm?: boolean;
  /** For a question that must have an answer. Screen readers then read the text at once. */
  isAlert?: boolean;
  /** For a dialog with a table. */
  isWide?: boolean;
  /** Leaves space for a full page beside the fields of the form. */
  withPreview?: boolean;
  /** Finds the next place for the focus when the control that has opened the dialog is gone. */
  onFocusLost?: (() => void) | undefined;
}

/** Looks after the end of the dialog whether the focus is lost. */
function FocusCheck({ onLost }: { onLost: () => void }) {
  const [opener] = useState(() => document.activeElement);
  const lost = useRef(onLost);
  useEffect(() => {
    lost.current = onLost;
  });
  useEffect(() => () => findLostFocus(opener, () => lost.current()), [opener]);
  return null;
}

/**
 * A click beside a dialog that stays open gives the focus back to the field with the cursor. React Aria tries it
 * too, but in Safari the focus sometimes ends on the dialog, or on the page. The user would then type into
 * nothing, and on the page, Escape does nothing either.
 */
function useFocusBack() {
  const field = useRef<Element>(null);
  const isBeside = (event: MouseEvent) => event.target === event.currentTarget;
  return {
    onMouseDown: (event: MouseEvent) => {
      if (isBeside(event)) field.current = document.activeElement;
    },
    onClick: (event: MouseEvent) => {
      if (isBeside(event) && field.current instanceof HTMLElement) field.current.focus();
    },
  };
}

/**
 * A question or a small form above the page. The rest of the page waits. It
 * gives the focus back to the control that has opened it.
 */
export function Dialog({
  title,
  children,
  actions,
  note,
  isOpen,
  onClose,
  isForm,
  isAlert,
  isWide = false,
  withPreview = false,
  onFocusLost = focusContent,
}: DialogProps) {
  const closesBeside = !!onClose && !isForm;
  const focusBack = useFocusBack();
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const area = body.current;
    if (!isWide || !isOpen || !area) return;
    // A keyboard or a new note can make the area smaller without moving the focus.
    const watch = new ResizeObserver(() => {
      const field = document.activeElement;
      if (field && area.contains(field)) field.scrollIntoView({ block: 'nearest' });
    });
    watch.observe(area);
    return () => watch.disconnect();
  }, [isWide, isOpen]);
  return (
    <ModalOverlay
      className={styles.overlay}
      isOpen={isOpen}
      onOpenChange={(open) => !open && onClose?.()}
      isDismissable={closesBeside}
      isKeyboardDismissDisabled={!onClose}
      {...(closesBeside ? {} : focusBack)}
    >
      <Modal className={`${styles.sheet} ${isWide ? styles.wide : ''} ${withPreview ? styles.preview : ''}`}>
        <AriaDialog className={styles.dialog} role={isAlert ? 'alertdialog' : 'dialog'}>
          <div ref={body} className={styles.body}>
            <Heading slot="title" className={styles.title}>
              {title}
            </Heading>
            <div className={styles.content}>{children}</div>
          </div>
          <div className={styles.footer}>
            {note && <div className={styles.note}>{note}</div>}
            <div className={styles.actions}>{actions}</div>
          </div>
          <FocusCheck onLost={onFocusLost} />
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

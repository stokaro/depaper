import { type MouseEvent, type ReactNode, useEffect, useRef, useState } from 'react';
import { Dialog as AriaDialog, Heading, Modal, ModalOverlay } from 'react-aria-components';
import styles from './dialog.module.css';
import { focusContent } from './focus.ts';

interface DialogProps {
  title: string;
  children: ReactNode;
  /** The buttons at the end, the main one first. */
  actions: ReactNode;
  isOpen: boolean;
  /** Without it, Escape and a click beside the dialog do nothing. */
  onClose?: (() => void) | undefined;
  /** The user enters something. A click beside the dialog must not lose it, so only Escape and a button close it. */
  isForm?: boolean;
  /** For a question that must have an answer. Screen readers then read the text at once. */
  isAlert?: boolean;
  /** For a dialog with a table. */
  isWide?: boolean;
  /** Finds the next place for the focus when the control that has opened the dialog is gone. */
  onFocusLost?: (() => void) | undefined;
}

/** Milliseconds between two looks at the focus. */
const pause = 100;
/** A number of looks and not a time, because a busy page also comes to them late. */
const mostLooks = 20;

/**
 * Looks after the end of the dialog whether the focus is lost, because its control is gone by now.
 *
 * React Aria gives the focus back in the next frame, but a table does it only with its next rendering, which can
 * take long on a busy page. If something else has the focus by then, the table takes the first button of the
 * cell. So as long as the control is there, this waits.
 */
function FocusCheck({ onLost }: { onLost: () => void }) {
  const [opener] = useState(() => document.activeElement);
  const lost = useRef(onLost);
  useEffect(() => {
    lost.current = onLost;
  });
  useEffect(
    () => () => {
      const mayComeBack = () => opener !== document.body && opener?.isConnected;
      // After a click somewhere else, nothing may move the focus.
      const click = new AbortController();
      addEventListener('pointerdown', () => click.abort(), { capture: true, signal: click.signal });
      const look = (left: number) => {
        const isLost = !click.signal.aborted && document.activeElement === document.body;
        if (isLost && left > 0 && mayComeBack()) return void setTimeout(look, pause, left - 1);
        click.abort();
        if (isLost) lost.current();
      };
      requestAnimationFrame(() => setTimeout(look, pause, mostLooks));
    },
    [opener],
  );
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
  isOpen,
  onClose,
  isForm,
  isAlert,
  isWide = false,
  onFocusLost = focusContent,
}: DialogProps) {
  const closesBeside = !!onClose && !isForm;
  const focusBack = useFocusBack();
  return (
    <ModalOverlay
      className={styles.overlay}
      isOpen={isOpen}
      onOpenChange={(open) => !open && onClose?.()}
      isDismissable={closesBeside}
      isKeyboardDismissDisabled={!onClose}
      {...(closesBeside ? {} : focusBack)}
    >
      <Modal className={`${styles.sheet} ${isWide ? styles.wide : ''}`}>
        <AriaDialog className={styles.dialog} role={isAlert ? 'alertdialog' : 'dialog'}>
          <Heading slot="title" className={styles.title}>
            {title}
          </Heading>
          <div className={styles.content}>{children}</div>
          <div className={styles.actions}>{actions}</div>
          <FocusCheck onLost={onFocusLost} />
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

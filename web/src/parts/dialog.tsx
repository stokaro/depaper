import { type MouseEvent, type ReactNode, useEffect, useRef } from 'react';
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
  /** Finds the next place for the focus when the control that has opened the dialog is gone. */
  onFocusLost?: (() => void) | undefined;
}

/** Looks after the end of the dialog whether the focus is lost, because its control is gone by now. */
function FocusCheck({ onLost }: { onLost: () => void }) {
  const lost = useRef(onLost);
  useEffect(() => {
    lost.current = onLost;
  });
  useEffect(() => {
    const check = () => document.activeElement === document.body && lost.current();
    // React Aria gives the focus back in the next frame. A busy page can need long until then.
    return () => void requestAnimationFrame(() => setTimeout(check, 100));
  }, []);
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
      <Modal className={styles.sheet}>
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

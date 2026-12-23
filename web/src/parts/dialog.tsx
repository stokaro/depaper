import { type ReactNode, useEffect } from 'react';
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
  /** For a question that must have an answer. Screen readers then read the text at once. */
  isAlert?: boolean;
}

/** Looks after the end of the dialog whether the focus is lost, because its control is gone by now. */
function FocusCheck() {
  useEffect(() => {
    const check = () => document.activeElement === document.body && focusContent();
    // React Aria gives the focus back in the next frame. A busy page can need long until then.
    return () => void requestAnimationFrame(() => setTimeout(check, 100));
  }, []);
  return null;
}

/**
 * A question or a small form above the page. The rest of the page waits. It
 * gives the focus back to the control that has opened it.
 */
export function Dialog({ title, children, actions, isOpen, onClose, isAlert }: DialogProps) {
  return (
    <ModalOverlay
      className={styles.overlay}
      isOpen={isOpen}
      onOpenChange={(open) => !open && onClose?.()}
      isDismissable={!!onClose}
      isKeyboardDismissDisabled={!onClose}
    >
      <Modal className={styles.sheet}>
        <AriaDialog className={styles.dialog} role={isAlert ? 'alertdialog' : 'dialog'}>
          <Heading slot="title" className={styles.title}>
            {title}
          </Heading>
          <div className={styles.content}>{children}</div>
          <div className={styles.actions}>{actions}</div>
          <FocusCheck />
        </AriaDialog>
      </Modal>
    </ModalOverlay>
  );
}

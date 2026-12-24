import type { ReactNode } from 'react';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Dialog } from './dialog.tsx';
import { Failure } from './message.tsx';

/**
 * The question before something is removed. The text names it, or says how much it is, and what happens to it.
 * The dialog itself has the focus and not a button. So nobody removes something with one Enter too much.
 */
export function RemovalQuestion({
  title,
  confirm,
  children,
  isOpen,
  isBusy = false,
  error,
  onConfirm,
  onClose,
}: {
  title: string;
  /** The word on the button. It says what happens, and not only "yes". */
  confirm: string;
  children: ReactNode;
  isOpen: boolean;
  isBusy?: boolean;
  /** Why the server did not do it. */
  error?: Error | null;
  onConfirm: () => void;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  return (
    <Dialog
      isAlert
      title={title}
      isOpen={isOpen}
      onClose={onClose}
      actions={
        <>
          <ActionButton main isDisabled={isBusy} onPress={onConfirm}>
            {confirm}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      {children}
      {error && <Failure error={error} />}
    </Dialog>
  );
}

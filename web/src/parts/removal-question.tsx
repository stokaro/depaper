import { type ReactNode, useEffect, useRef } from 'react';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Dialog } from './dialog.tsx';
import { Failure, Message } from './message.tsx';

/**
 * Says that the question is another one now. The dialog gets the focus back from its button, so that nobody
 * confirms with a second Enter what they have not read.
 */
function Change({ children }: { children: ReactNode }) {
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => place.current?.closest<HTMLElement>('[role=alertdialog]')?.focus(), []);
  return (
    <div ref={place}>
      <Message kind="info">{children}</Message>
    </div>
  );
}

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
  change,
  onConfirm,
  onClose,
  onFocusLost,
}: {
  title: string;
  /** The word on the button. It says what happens, and not only "yes". */
  confirm: string;
  children: ReactNode;
  isOpen: boolean;
  isBusy?: boolean;
  /** Why the server did not do it. */
  error?: Error | null;
  /** The text has changed since the user has confirmed it. Nothing is removed yet. `count` is another one each time. */
  change?: { count: number; text: string } | undefined;
  onConfirm: () => void;
  onClose: () => void;
  onFocusLost?: (() => void) | undefined;
}) {
  const { text } = useLanguage();
  return (
    <Dialog
      isAlert
      title={title}
      isOpen={isOpen}
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={
        <>
          <ActionButton main isDisabled={isBusy} onPress={onConfirm}>
            {confirm}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      {change && <Change key={change.count}>{change.text}</Change>}
      {children}
      {error && <Failure error={error} />}
    </Dialog>
  );
}

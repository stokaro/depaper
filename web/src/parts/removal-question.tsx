import { type ReactNode, useEffect, useRef } from 'react';
import { useLanguage } from '../text/language.tsx';
import { ActionButton } from './button.tsx';
import { Dialog } from './dialog.tsx';
import { Failure, Message } from './message.tsx';

/** What has changed since the user has confirmed a question. `count` is another one each time. */
export interface QuestionNews {
  count: number;
  text: string;
  /** Something went wrong. */
  isAlarm?: boolean;
  /** Only says what the page is doing, so the focus stays where it is. */
  isQuiet?: boolean;
  /** The question waits for something that has failed. */
  onRetry?: () => void;
}

/**
 * Says that the question is another one now. The dialog gets the focus back from its button, so that nobody
 * confirms with a second Enter what they have not read.
 */
export function QuestionChange({ change }: { change: QuestionNews | undefined }) {
  return change ? <News key={change.count} {...change} /> : null;
}

function News({ text: words, isAlarm, isQuiet, onRetry }: QuestionNews) {
  const { text } = useLanguage();
  const place = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!isQuiet) place.current?.closest<HTMLElement>('[role=alertdialog], [role=dialog]')?.focus();
  }, [isQuiet]);
  return (
    <div ref={place}>
      <Message
        kind={isAlarm ? 'alarm' : 'info'}
        actions={onRetry && <ActionButton onPress={onRetry}>{text('try-again')}</ActionButton>}
      >
        {words}
      </Message>
    </div>
  );
}

/**
 * The question before something is removed, or before many objects change. The text names it, or says how much it
 * is, and what happens to it.
 * The dialog itself has the focus and not a button. So nobody does it with one Enter too much.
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
  /** The question is another one since the user has confirmed it. */
  change?: QuestionNews | undefined;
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
      <QuestionChange change={change} />
      {children}
      {error && <Failure error={error} />}
    </Dialog>
  );
}

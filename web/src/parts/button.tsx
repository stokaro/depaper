import { type AnchorHTMLAttributes, type ReactNode, type RefAttributes, useId } from 'react';
import { Button, type ButtonProps, Focusable } from 'react-aria-components';
import { notify } from '../notices/store.ts';
import styles from './button.module.css';
import { Hint } from './hint.tsx';

/**
 * A button that does nothing at the moment keeps the focus. Browsers take it away from a disabled one, for
 * example when somebody saves with the keyboard, and the keyboard would start again at the top of the page.
 */
function reachable({ isDisabled, ...props }: ButtonProps): ButtonProps {
  return isDisabled ? { ...props, 'aria-disabled': true, type: 'button', onPress: () => {} } : props;
}

type ActionButtonProps = ButtonProps & RefAttributes<HTMLButtonElement> & { main?: boolean };

/** The main action of a page is filled, all others have an outline. */
export function ActionButton({ main, ...props }: ActionButtonProps) {
  return <Button {...reachable(props)} className={`${styles.button} ${main ? styles.main : ''}`} />;
}

/**
 * A button with a `reason` does nothing but say why: next to it for the pointer and the focus, as its
 * description for a screen reader, and as a notice after a press, because a finger has no pointer.
 */
function useRefusal(reason: string | undefined) {
  const id = useId();
  if (reason === undefined) return { refused: undefined, words: null };
  return {
    refused: {
      'aria-disabled': true,
      'aria-describedby': id,
      onPress: () => void notify({ kind: 'info', text: reason }),
    },
    words: (
      <span id={id} hidden>
        {reason}
      </span>
    ),
  };
}

/** An action that this user cannot do with every object. The `reason` says why, and nothing means that it works. */
export function RefusableButton({ reason, ...props }: ActionButtonProps & { reason: string | undefined }) {
  const { refused, words } = useRefusal(reason);
  return (
    <>
      <Hint text={reason ?? ''} isOff={reason === undefined}>
        <ActionButton {...props} {...refused} />
      </Hint>
      {words}
    </>
  );
}

/**
 * A button with only a sign. Its label appears next to it when the pointer or the focus is there. It can have a
 * `reason`, see `RefusableButton`.
 */
export function IconButton({
  label,
  icon,
  reason,
  ...props
}: Omit<ButtonProps, 'children'> &
  RefAttributes<HTMLButtonElement> & { label: string; icon: ReactNode; reason?: string | undefined }) {
  const { refused, words } = useRefusal(reason);
  return (
    <>
      <Hint text={reason ?? label}>
        <Button {...reachable(props)} {...refused} aria-label={label} className={styles.icon}>
          {icon}
        </Button>
      </Hint>
      {words}
    </>
  );
}

/** The same look for a link to a file of the server. The browser follows it itself. */
export function IconLink({
  label,
  icon,
  href,
  ...props
}: Omit<AnchorHTMLAttributes<HTMLAnchorElement>, 'children'> & {
  label: string;
  icon: ReactNode;
  href: string;
}) {
  return (
    <Hint text={label}>
      <Focusable>
        <a {...props} href={href} aria-label={label} className={styles.icon}>
          {icon}
        </a>
      </Focusable>
    </Hint>
  );
}

import type { AnchorHTMLAttributes, ReactNode } from 'react';
import { Button, type ButtonProps, Focusable } from 'react-aria-components';
import styles from './button.module.css';
import { Hint } from './hint.tsx';

/**
 * A button that does nothing at the moment keeps the focus. Browsers take it away from a disabled one, for
 * example when somebody saves with the keyboard, and the keyboard would start again at the top of the page.
 */
function reachable({ isDisabled, ...props }: ButtonProps): ButtonProps {
  return isDisabled ? { ...props, 'aria-disabled': true, type: 'button', onPress: () => {} } : props;
}

/** The main action of a page is filled, all others have an outline. */
export function ActionButton({ main, ...props }: ButtonProps & { main?: boolean }) {
  return <Button {...reachable(props)} className={`${styles.button} ${main ? styles.main : ''}`} />;
}

/** A button with only a sign. Its label appears next to it when the pointer or the focus is there. */
export function IconButton({
  label,
  icon,
  ...props
}: Omit<ButtonProps, 'children'> & { label: string; icon: ReactNode }) {
  return (
    <Hint text={label}>
      <Button {...reachable(props)} aria-label={label} className={styles.icon}>
        {icon}
      </Button>
    </Hint>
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

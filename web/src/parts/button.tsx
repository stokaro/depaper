import type { ReactNode } from 'react';
import { Button, type ButtonProps } from 'react-aria-components';
import styles from './button.module.css';
import { Hint } from './hint.tsx';

/** The main action of a page is filled, all others have an outline. */
export function ActionButton({ main, ...props }: ButtonProps & { main?: boolean }) {
  return <Button {...props} className={`${styles.button} ${main ? styles.main : ''}`} />;
}

/** A button with only a sign. Its label appears next to it when the pointer or the focus is there. */
export function IconButton({
  label,
  icon,
  ...props
}: Omit<ButtonProps, 'children'> & { label: string; icon: ReactNode }) {
  return (
    <Hint text={label}>
      <Button {...props} aria-label={label} className={styles.icon}>
        {icon}
      </Button>
    </Hint>
  );
}

import { Button, type ButtonProps } from 'react-aria-components';
import styles from './button.module.css';

/** The main action of a page is filled, all others have an outline. */
export function ActionButton({ main, ...props }: ButtonProps & { main?: boolean }) {
  return <Button {...props} className={`${styles.button} ${main ? styles.main : ''}`} />;
}

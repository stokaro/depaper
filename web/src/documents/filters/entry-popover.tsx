import type { ReactNode, RefObject } from 'react';
import { Dialog, Popover } from 'react-aria-components';
import styles from './entry-list.module.css';

/** The window above the page for such a list. Without a trigger, it belongs to the `DialogTrigger` around it. */
export function EntryPopover({
  label,
  children,
  ...props
}: {
  label: string;
  children: ReactNode;
  triggerRef?: RefObject<Element | null>;
  isOpen?: boolean;
  onOpenChange?: (isOpen: boolean) => void;
}) {
  return (
    <Popover {...props} className={styles.popover ?? ''} placement="bottom start">
      <Dialog aria-label={label} className={styles.dialog ?? ''}>
        {children}
      </Dialog>
    </Popover>
  );
}

import type { ReactNode } from 'react';
import { Button, Dialog, DialogTrigger, Popover } from 'react-aria-components';
import { IconButton } from '../../parts/button.tsx';
import { CrossIcon, DownIcon } from '../../parts/icons.tsx';
import { useLanguage } from '../../text/language.tsx';
import styles from './choice-menu.module.css';

/** A button that opens a window with filters. It says what is chosen, and a second button takes this away. */
export function MenuFrame({
  label,
  says,
  isActive,
  isOpen,
  onOpenChange,
  onClear,
  children,
}: {
  label: string;
  says: string | undefined;
  isActive: boolean;
  isOpen: boolean;
  onOpenChange: (isOpen: boolean) => void;
  onClear: () => void;
  /** The popover. */
  children: ReactNode;
}) {
  const { text } = useLanguage();
  return (
    <div className={styles.menu} data-active={isActive || undefined}>
      <DialogTrigger isOpen={isOpen} onOpenChange={onOpenChange}>
        <Button className={styles.button ?? ''}>
          <span>{label}</span>
          {isActive && says && (
            <span className={styles.says} dir="auto">
              {says}
            </span>
          )}
          <DownIcon />
        </Button>
        {children}
      </DialogTrigger>
      {isActive && (
        <IconButton label={text('remove-filter', { name: label })} icon={<CrossIcon />} onPress={onClear} />
      )}
    </div>
  );
}

/** The window for a menu that has fields, and no list to search in. */
export const FieldsPopover = ({ label, children }: { label: string; children: ReactNode }) => (
  <Popover className={styles.window ?? ''} placement="bottom start">
    <Dialog aria-label={label} className={styles.fields ?? ''}>
      {children}
    </Dialog>
  </Popover>
);

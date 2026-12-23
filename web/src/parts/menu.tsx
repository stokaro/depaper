import type { ReactNode } from 'react';
import {
  Menu as AriaMenu,
  MenuItem,
  type MenuItemProps,
  type MenuProps,
  MenuTrigger,
  Popover,
  Separator,
} from 'react-aria-components';
import styles from './menu.module.css';

/** A list of actions that a button opens. The button is the first child. */
export function MenuOf<Item extends object>({
  button,
  before,
  ...props
}: MenuProps<Item> & { button: ReactNode; before?: ReactNode }) {
  return (
    <MenuTrigger>
      {button}
      <Popover className={styles.popover}>
        {before}
        <AriaMenu {...props} className={styles.menu} />
      </Popover>
    </MenuTrigger>
  );
}

/** One action. With `href`, it is a link that also opens in a new tab. */
export function Action({
  icon,
  children,
  ...props
}: Omit<MenuItemProps, 'children'> & { icon?: ReactNode; children: string }) {
  return (
    <MenuItem {...props} className={styles.item} textValue={children}>
      {icon}
      {children}
    </MenuItem>
  );
}

export const ActionLine = () => <Separator className={styles.line} />;

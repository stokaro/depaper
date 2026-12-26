import type { ReactNode } from 'react';
import {
  Menu as AriaMenu,
  Header,
  MenuItem,
  type MenuItemProps,
  type MenuProps,
  MenuSection,
  type MenuSectionProps,
  MenuTrigger,
  Popover,
  Separator,
} from 'react-aria-components';
import styles from './menu.module.css';

/** A list of actions that a button opens. The button is the first child. */
export function MenuOf<Item extends object>({
  button,
  before,
  onOpenChange,
  ...props
}: MenuProps<Item> & {
  button: ReactNode;
  before?: ReactNode;
  onOpenChange?: (isOpen: boolean) => void;
}) {
  return (
    <MenuTrigger {...(onOpenChange && { onOpenChange })}>
      {button}
      <Popover className={styles.popover}>
        {before}
        <AriaMenu {...props} className={styles.menu} />
      </Popover>
    </MenuTrigger>
  );
}

/** One action. With `href`, it is a link that also opens in a new tab. `isName` is for a name of an object. */
export function Action({
  icon,
  isName = false,
  children,
  ...props
}: Omit<MenuItemProps, 'children'> & { icon?: ReactNode; isName?: boolean; children: string }) {
  return (
    <MenuItem {...props} className={styles.item} textValue={children}>
      {icon}
      {isName ? <span dir="auto">{children}</span> : children}
    </MenuItem>
  );
}

export const ActionLine = () => <Separator className={styles.line} />;

/** A group of entries with a heading. With `selectionMode`, a sign marks the chosen ones. */
export function MenuPart<Item extends object>({
  title,
  children,
  ...props
}: MenuSectionProps<Item> & { title: string; children: ReactNode }) {
  return (
    <MenuSection {...props} className={styles.part ?? ''}>
      <Header className={styles.heading}>{title}</Header>
      {children}
    </MenuSection>
  );
}

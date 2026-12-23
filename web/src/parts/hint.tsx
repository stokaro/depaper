import type { ReactNode } from 'react';
import { type Placement, Tooltip, TooltipTrigger } from 'react-aria-components';
import styles from './hint.module.css';

/** Shows the name of a control that has only a sign, for the pointer and for the focus of the keyboard. */
export function Hint({
  text,
  placement = 'bottom',
  isOff,
  children,
}: {
  text: string;
  placement?: Placement;
  isOff?: boolean;
  children: ReactNode;
}) {
  return (
    <TooltipTrigger delay={400} isDisabled={isOff ?? false}>
      {children}
      <Tooltip placement={placement} offset={6} className={styles.hint}>
        {text}
      </Tooltip>
    </TooltipTrigger>
  );
}

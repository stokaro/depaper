import type { ButtonHTMLAttributes, KeyboardEvent, SyntheticEvent } from 'react';
import { Link, type LinkProps } from 'react-router';

const stop = (event: SyntheticEvent) => event.stopPropagation();

/**
 * Properties for a control inside of a row or a card that has an action
 * itself. The row must not see the press. It takes a press of half a second
 * for a long one, and then the control does nothing.
 */
export const insideRow = {
  onPointerDown: stop,
  onDoubleClick: stop,
  // The arrow keys still move inside of the list.
  onKeyDown: (event: KeyboardEvent) => {
    if (event.key === 'Enter' || event.key === ' ') event.stopPropagation();
  },
};

/** A link in a row. */
export const RowLink = (props: LinkProps) => <Link {...props} {...insideRow} />;

/** A button in a row. A list has hundreds of them, so it is as light as possible. */
export const RowButton = (props: ButtonHTMLAttributes<HTMLButtonElement>) => (
  <button {...props} {...insideRow} type="button" />
);

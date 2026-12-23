import { Link, type LinkProps } from 'react-router';

/**
 * A link in a row that has an action itself. The row must not see the press. It takes a press of half a second
 * for a long one, and then the link does nothing.
 */
export const RowLink = (props: LinkProps) => (
  <Link {...props} onPointerDown={(event) => event.stopPropagation()} />
);

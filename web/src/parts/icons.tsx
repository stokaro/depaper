import type { ReactNode } from 'react';

/** Small signs, drawn for Depaper on a grid of 16. The control around them has the name. */
function Icon({ children, mirrored }: { children: ReactNode; mirrored?: boolean }) {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.75"
      strokeLinecap="square"
      aria-hidden="true"
      data-mirrored={mirrored || undefined}
    >
      {children}
    </svg>
  );
}

export const DownIcon = () => (
  <Icon>
    <path d="M4 6l4 4 4-4" />
  </Icon>
);
export const UpIcon = () => (
  <Icon>
    <path d="M4 10l4-4 4 4" />
  </Icon>
);
/** Points against the reading direction. */
export const BackIcon = () => (
  <Icon mirrored>
    <path d="M10 4L6 8l4 4" />
  </Icon>
);
/** Points in the reading direction. */
export const ForwardIcon = () => (
  <Icon mirrored>
    <path d="M6 4l4 4-4 4" />
  </Icon>
);
export const PlusIcon = () => (
  <Icon>
    <path d="M8 3.5v9M3.5 8h9" />
  </Icon>
);
export const MinusIcon = () => (
  <Icon>
    <path d="M3.5 8h9" />
  </Icon>
);
export const CrossIcon = () => (
  <Icon>
    <path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
  </Icon>
);
export const CalendarIcon = () => (
  <Icon>
    <path d="M2.5 4h11v9.5h-11zM2.5 7h11M5.5 2.5V4M10.5 2.5V4" />
  </Icon>
);

import { type ComponentType, createContext } from 'react';

/** These dialogs can outlive the button that opens them when the page or the menu changes. */
export interface Guide {
  load: () => Promise<
    ComponentType<{ isOpen: boolean; onClose: () => void; onFocusLost: (() => void) | undefined }>
  >;
  tour?: boolean;
}

export const ShowGuide = createContext<(guide: Guide) => void>(() => {});
export const InTour = createContext(false);

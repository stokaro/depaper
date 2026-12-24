import type { Selection } from 'react-aria-components';
import type { Document } from '../../api/client.ts';

/** What the three forms of the list have in common. */
export interface FormProps {
  documents: Document[];
  selected: Selection;
  onSelect: (selected: Selection) => void;
  /** The document that the user comes back from. */
  opened: number | undefined;
  /** Gets the row or the card of the document that the user comes back from, when it is in the page. */
  refOf: (id: number) => ((element: HTMLElement | null) => void) | undefined;
}

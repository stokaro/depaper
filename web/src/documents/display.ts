/** Column layout and the fields this user can see. */

import { createContext, useContext, useMemo } from 'react';
import { may, type Right } from '../pages/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { type CustomKey, isCustomKey } from './custom-fields.ts';
import type { OrderField } from './list-address.ts';

import {
  type ChangeDisplay,
  type Display,
  type FieldId,
  fieldIds,
  useStoredDisplay,
} from './stored-display.ts';

export {
  type Display,
  type FieldId,
  type Form,
  fieldIds,
  forms,
  readDisplay,
  useListAddress,
} from './stored-display.ts';

interface Field {
  name: MessageId;
  sort?: OrderField;
  /** Without this right, the server does not name the objects. */
  right?: Right;
  /** The width of the column. */
  width: string;
}

/** The names are the ones that saved views use. The order is the one of the columns. */
export const fields = {
  title: { name: 'column-title', sort: 'title', width: 'minmax(15rem, 3fr)' },
  correspondent: {
    name: 'column-correspondent',
    sort: 'correspondent__name',
    right: 'view_correspondent',
    width: 'minmax(8.5rem, 1.5fr)',
  },
  created: { name: 'column-created', sort: 'created', width: 'max-content' },
  documenttype: {
    name: 'column-type',
    sort: 'document_type__name',
    right: 'view_documenttype',
    width: 'minmax(7rem, 1fr)',
  },
  tag: { name: 'column-tags', right: 'view_tag', width: 'minmax(14rem, 2fr)' },
  asn: { name: 'column-serial', sort: 'archive_serial_number', width: 'max-content' },
  pagecount: { name: 'column-pages', sort: 'page_count', width: 'max-content' },
  storagepath: {
    name: 'column-path',
    sort: 'storage_path__name',
    right: 'view_storagepath',
    width: 'minmax(6.5rem, 1fr)',
  },
  owner: { name: 'column-owner', sort: 'owner', width: 'minmax(6rem, 0.75fr)' },
  note: { name: 'column-notes', sort: 'num_notes', right: 'view_note', width: 'max-content' },
  shared: { name: 'column-shared', width: 'max-content' },
  added: { name: 'column-added', sort: 'added', width: 'max-content' },
} as const satisfies Record<FieldId, Field>;

/** The page of a saved view has a form and columns of its own. */
export const DisplayContext = createContext<[Display, ChangeDisplay] | undefined>(undefined);

/** The form and the columns of the list around this part. */
export function useDisplay(): [Display, ChangeDisplay] {
  const stored = useStoredDisplay();
  return useContext(DisplayContext) ?? stored;
}

/**
 * The fields that the user can choose, and the chosen ones among them. A custom field is visible only after
 * the user has chosen it, and `custom` has these ones.
 */
export function useFields(): { offered: FieldId[]; visible: FieldId[]; custom: CustomKey[] } {
  const myself = useMyself();
  const hasNotes = usePreference('notes_enabled');
  const [{ fields: chosen }] = useDisplay();
  return useMemo(() => {
    const offered = fieldIds.filter((id) => {
      const field: Field = fields[id];
      return (!field.right || may(myself, field.right)) && (id !== 'note' || hasNotes);
    });
    const custom = Object.keys(chosen).filter(isCustomKey);
    return {
      offered,
      visible: offered.filter((id) => chosen[id] ?? id !== 'added'),
      custom: custom.filter((key) => chosen[key]),
    };
  }, [myself, hasNotes, chosen]);
}

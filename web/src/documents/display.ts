/**
 * What the list looks like: the form, the visible fields, and the address of
 * the plain list. The browser remembers it for each user and installation.
 */

import { createContext, useContext, useMemo, useSyncExternalStore } from 'react';
import { basePath } from '../address.ts';
import { may, type Right } from '../pages/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { type CustomKey, isCustomKey } from './custom-fields.ts';
import type { OrderField } from './list-address.ts';

/** The names are the ones that saved views use. */
export const forms = ['table', 'smallCards', 'largeCards'] as const;
export type Form = (typeof forms)[number];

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
} as const satisfies Record<string, Field>;

export type FieldId = keyof typeof fields;
export const fieldIds = Object.keys(fields) as FieldId[];

const isField = (name: string) => Object.hasOwn(fields, name) || isCustomKey(name);

export interface Display {
  form: Form;
  /** Only what the user has changed, so that a new field appears for everybody. */
  fields: Partial<Record<FieldId | CustomKey, boolean>>;
  /** The query of the plain list, with its question mark. */
  list: string;
}

const standard: Display = { form: 'smallCards', fields: {}, list: '' };

/** Another version may have written it, and a user can change it by hand. */
export function readDisplay(stored: string | null): Display {
  try {
    const { form, fields: chosen, list } = JSON.parse(stored ?? '{}');
    return {
      form: forms.find((one) => one === form) ?? standard.form,
      fields: Object.fromEntries(
        Object.entries<boolean>(chosen ?? {}).filter(
          ([id, isVisible]) => isField(id) && typeof isVisible === 'boolean',
        ),
      ),
      list: typeof list === 'string' && list.startsWith('?') ? list : '',
    };
  } catch {
    return standard;
  }
}

const known = new Map<string, Display>();
const listeners = new Set<() => void>();

function current(key: string): Display {
  let display = known.get(key);
  if (!display) {
    let stored: string | null = null;
    // A browser can refuse the storage. Then the choice lives as long as the page.
    try {
      stored = localStorage.getItem(key);
    } catch {}
    display = readDisplay(stored);
    known.set(key, display);
  }
  return display;
}

/** The form and the fields that are named here, and all others as they are. */
const merged = (display: Display, changes: Partial<Display>): Display => ({
  ...display,
  ...changes,
  fields: { ...display.fields, ...changes.fields },
});

function change(key: string, changes: Partial<Display>): void {
  known.set(key, merged(current(key), changes));
  try {
    // Another tab can have stored something since this page was loaded. This tab changes only its own part.
    localStorage.setItem(key, JSON.stringify(merged(readDisplay(localStorage.getItem(key)), changes)));
  } catch {}
  for (const listener of listeners) listener();
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

type ChangeDisplay = (changes: Partial<Display>) => void;

/** The page of a saved view has a form and columns of its own. */
export const DisplayContext = createContext<[Display, ChangeDisplay] | undefined>(undefined);

/** The form and the columns of the list around this part. */
export function useDisplay(): [Display, ChangeDisplay] {
  const stored = useStoredDisplay();
  return useContext(DisplayContext) ?? stored;
}

function useStoredDisplay(): [Display, ChangeDisplay] {
  const { user } = useMyself();
  const key = `depaper ${basePath} ${user.id} documents`;
  const display = useSyncExternalStore(subscribe, () => current(key));
  return [display, (changes) => change(key, changes)];
}

/** The address of the plain list with the order and the filters of the last visit. */
export const useListAddress = (): string => `/documents${useStoredDisplay()[0].list}`;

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

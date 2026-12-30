/** Navigation needs the last list address before the document page loads. */

import { useSyncExternalStore } from 'react';
import { basePath } from '../address.ts';
import { useMyself } from '../start/app.tsx';
import { type CustomKey, isCustomKey } from './custom-fields.ts';

/** The names are the ones that saved views use. */
export const forms = ['table', 'smallCards', 'largeCards'] as const;
export type Form = (typeof forms)[number];

/** Saved views and the document list share this column order. */
export const fieldIds = [
  'title',
  'correspondent',
  'created',
  'documenttype',
  'tag',
  'asn',
  'pagecount',
  'storagepath',
  'owner',
  'note',
  'shared',
  'added',
] as const;
export type FieldId = (typeof fieldIds)[number];

const isField = (name: string) => fieldIds.includes(name as FieldId) || isCustomKey(name);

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

export type ChangeDisplay = (changes: Partial<Display>) => void;

export function useStoredDisplay(): [Display, ChangeDisplay] {
  const { user } = useMyself();
  const key = `depaper ${basePath} ${user.id} documents`;
  const display = useSyncExternalStore(subscribe, () => current(key));
  return [display, (changes) => change(key, changes)];
}

/** The address of the plain list with the order and the filters of the last visit. */
export const useListAddress = (): string => `/documents${useStoredDisplay()[0].list}`;

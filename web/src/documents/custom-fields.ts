/** The custom fields of a document as fields of its form. Each one is changed, merged and refused by itself. */

import type { CustomValue } from '../api/client.ts';
import type { components } from '../api/schema.ts';
import type { CustomEntry } from '../parts/custom-value-field.tsx';

type StoredValue = components['schemas']['DocumentCustomField'];

/** The same name as in the settings of a saved view. */
export type CustomKey = `custom_field_${number}`;

/** A field that is missing is not on the document. One without a value is null. */
export type CustomEntries = { [key: CustomKey]: CustomEntry | undefined };

export const customKey = (id: number): CustomKey => `custom_field_${id}`;

/** The ID in the name of a custom field, or nothing if it is another name. */
export function customIdOf(name: string): number | undefined {
  const [, id] = /^custom_field_(\d+)$/.exec(name) ?? [];
  return id === undefined ? undefined : Number(id);
}

export const isCustomKey = (name: string): name is CustomKey => customIdOf(name) !== undefined;

export const entriesOf = (values: readonly StoredValue[]): CustomEntries =>
  Object.fromEntries(values.map(({ field, value }) => [customKey(field), value]));

/**
 * The complete list for the server, because a field that is missing there goes away. It begins with the
 * newest list of the server, so that also a field stays that this user does not know. Nothing comes back if
 * the user has changed no custom field.
 */
export function listWith(
  stored: readonly StoredValue[],
  edits: Readonly<CustomEntries>,
): StoredValue[] | undefined {
  const changes = Object.entries(edits).flatMap(([name, entry]) => {
    const field = customIdOf(name);
    if (field === undefined) return [];
    // For the server, a list without entries is a value too.
    const isEmpty = Array.isArray(entry) && entry.length === 0;
    return [{ field, value: isEmpty ? null : (entry as CustomValue | undefined) }];
  });
  if (!changes.length) return undefined;
  const changed = new Map(changes.map(({ field, value }) => [field, value]));
  const kept = stored.flatMap((one) => {
    if (!changed.has(one.field)) return [one];
    const value = changed.get(one.field);
    return value === undefined ? [] : [{ ...one, value }];
  });
  const known = new Set(stored.map(({ field }) => field));
  const added = changes.flatMap(({ field, value }) =>
    known.has(field) || value === undefined ? [] : [{ field, value }],
  );
  return [...kept, ...added];
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

/** The server names a wrong custom field by its place in the list. This gives it the name in the form. */
export function atCustomFields(answer: unknown, sent: readonly StoredValue[] | undefined): unknown {
  if (!isObject(answer) || !sent) return answer;
  const { custom_fields: places, ...others } = answer;
  // Missing keys leave an empty object for each valid row. A list of strings
  // describes the entire list, so it must stay with the form.
  if (!isObject(places) && !(Array.isArray(places) && places.every(isObject))) return answer;
  const named = Object.entries(places).flatMap(([place, reason]) => {
    if (isObject(reason) && Object.keys(reason).length === 0) return [];
    const field = sent[Number(place)]?.field;
    // The whole list can be wrong too. Then the reason belongs to no field, and the user must read it all the same.
    if (field === undefined) return [['custom_fields', reason]];
    return [[customKey(field), isObject(reason) ? Object.values(reason).flat() : reason]];
  });
  return { ...others, ...Object.fromEntries(named) };
}

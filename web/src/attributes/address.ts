/** The filter, the order and the page of a list of labels, as they stand in the address. */

import type { LabelKind } from './kinds.ts';

/** The names are the ones of the API. */
const orderFields = [
  'name',
  'matching_algorithm',
  'document_count',
  'color',
  'last_correspondence',
  'path',
] as const;

export type LabelOrderField = (typeof orderFields)[number];

export interface LabelOrder {
  field: LabelOrderField;
  descending: boolean;
}

/** Only one kind has these fields, and the server refuses them for the others. */
const onlyFor: Partial<Record<LabelOrderField, LabelKind>> = {
  color: 'tags',
  last_correspondence: 'correspondents',
  path: 'storage_paths',
};

export const orderText = ({ field, descending }: LabelOrder): string => `${descending ? '-' : ''}${field}`;

/** Without an order, the server sorts by the name. */
export function orderFrom(address: URLSearchParams, kind: LabelKind): LabelOrder | undefined {
  const field = orderFields.find((name) => name === address.get('sort'));
  if (!field || (onlyFor[field] ?? kind) !== kind) return undefined;
  return { field, descending: address.get('reverse') === '1' };
}

/** The next order after a press on the title of a column: up, down, and then none. */
export function nextOrder(order: LabelOrder | undefined, field: LabelOrderField): LabelOrder | undefined {
  if (order?.field !== field) return { field, descending: false };
  return order.descending ? undefined : { field, descending: true };
}

export function withLabelOrder(address: URLSearchParams, order: LabelOrder | undefined): URLSearchParams {
  const next = new URLSearchParams(address);
  for (const name of ['sort', 'reverse', 'page']) next.delete(name);
  if (order) next.set('sort', order.field);
  if (order?.descending) next.set('reverse', '1');
  return next;
}

export const nameFrom = (address: URLSearchParams): string => address.get('name')?.trim() ?? '';

export function withName(address: URLSearchParams, name: string): URLSearchParams {
  const next = new URLSearchParams(address);
  for (const parameter of ['name', 'page']) next.delete(parameter);
  if (name.trim()) next.set('name', name.trim());
  return next;
}

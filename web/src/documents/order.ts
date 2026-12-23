/** The order and the filters of the document list, as they stand in the address (#53, #54). */

export const orderFields = [
  'title',
  'correspondent__name',
  'created',
  'document_type__name',
  'archive_serial_number',
  'page_count',
] as const;

export type OrderField = (typeof orderFields)[number];

export interface Order {
  field: OrderField;
  descending: boolean;
}

export function orderFrom(address: URLSearchParams): Order {
  const field = orderFields.find((name) => name === address.get('sort'));
  return field
    ? { field, descending: address.get('reverse') === '1' }
    : { field: 'created', descending: true };
}

/** Writes the order into the address and leaves all other parameters alone. */
export function orderParameters(address: URLSearchParams, { field, descending }: Order): URLSearchParams {
  const next = new URLSearchParams(address);
  next.set('sort', field);
  if (descending) next.set('reverse', '1');
  else next.delete('reverse');
  return next;
}

/** Parameters of the address that are not filters. */
const others = ['sort', 'reverse', 'page', 'view'];

/** Every other parameter has the name and the value that the API takes, for example `tags__id__all=3`. */
export function filtersFrom(address: URLSearchParams): Record<string, string> {
  return Object.fromEntries([...address].filter(([name]) => !others.includes(name)));
}

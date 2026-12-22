/** The order of the document list, as it stands in the address (#53). */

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

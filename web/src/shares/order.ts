/** The columns that can sort one of the lists, with the names of the API. */
export type LinkOrderField = 'document__title' | 'created' | 'expiration' | 'status';

export interface LinkOrder {
  field: LinkOrderField;
  descending: boolean;
}

/** The newest link is the first one. */
const usual: LinkOrder = { field: 'created', descending: true };

/** The order in the address. A field that the list does not have counts as none. */
export function linkOrderFrom(address: URLSearchParams, fields: readonly LinkOrderField[]): LinkOrder {
  const field = fields.find((name) => name === address.get('sort'));
  return field ? { field, descending: address.get('reverse') === '1' } : usual;
}

/** A press on the title of the column turns its order around, and another column begins from the start. */
export function withLinkOrder(address: URLSearchParams, now: LinkOrder, field: LinkOrderField) {
  const next = new URLSearchParams(address);
  for (const name of ['reverse', 'page']) next.delete(name);
  next.set('sort', field);
  if (now.field === field && !now.descending) next.set('reverse', '1');
  return next;
}

export const orderingText = ({ field, descending }: LinkOrder): string => `${descending ? '-' : ''}${field}`;

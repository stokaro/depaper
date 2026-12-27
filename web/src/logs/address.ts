/** How many lines the page can show. */
export const limits = ['100', '1000', '5000', '20000'] as const;
export type Limit = (typeof limits)[number];

const usual: Limit = '5000';

/** The current file of a log, as it is in the folder of the server. */
export const fileOf = (name: string): string => `${name}.log`;

/** An address can have any words. */
export const limitFrom = (address: URLSearchParams): Limit =>
  limits.find((limit) => limit === address.get('limit')) ?? usual;

export const logFrom = (address: URLSearchParams): string | undefined => address.get('log') ?? undefined;

export function withLimit(address: URLSearchParams, limit: Limit): URLSearchParams {
  const next = new URLSearchParams(address);
  if (limit === usual) next.delete('limit');
  else next.set('limit', limit);
  return next;
}

export function withLog(address: URLSearchParams, name: string): URLSearchParams {
  const next = new URLSearchParams(address);
  next.set('log', name);
  return next;
}

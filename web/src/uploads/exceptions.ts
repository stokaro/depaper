/** A document that an operation did not treat as the user wanted, and the reason of the server. */
export interface Exception {
  id: number;
  reason: string;
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null;

/** The description of the API leaves the content of a result open, so everything is looked at. */
export const exceptionsFrom = (value: unknown): Exception[] =>
  Array.isArray(value)
    ? value.flatMap((one) =>
        isObject(one) && typeof one.document_id === 'number'
          ? [{ id: one.document_id, reason: String(one.reason) }]
          : [],
      )
    : [];

/** So many documents have their names in a message. */
export const mostNamed = 5;

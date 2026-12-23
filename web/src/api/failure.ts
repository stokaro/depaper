import type { components } from './schema.ts';

/**
 * What went wrong, by what the interface has to do about it:
 *
 * - `away`: no answer, or only one of a proxy. The interface waits for the server.
 * - `signed-out`: the session is over. The user can sign in again and go on.
 * - `forbidden`: the user has not the right.
 * - `missing`: there is no such object, or the user may not see it.
 * - `refused`: a value is wrong. The reasons belong to the fields of the form.
 * - `busy`: too many requests. The same one can succeed later.
 * - `broken`: an error of the server.
 */
export type FailureKind = 'away' | 'signed-out' | 'forbidden' | 'missing' | 'refused' | 'busy' | 'broken';

function kindOf(status: number): FailureKind {
  if ([502, 503, 504].includes(status)) return 'away';
  if (status === 401) return 'signed-out';
  if (status === 403) return 'forbidden';
  if (status === 404) return 'missing';
  if (status === 429) return 'busy';
  return status >= 500 ? 'broken' : 'refused';
}

const textOf = (reason: unknown): string =>
  Array.isArray(reason) ? reason.map(textOf).join(' ') : typeof reason === 'string' ? reason : '';

/** A request without success. */
export class RequestError extends Error {
  readonly kind: FailureKind;
  /** It is missing when no answer came. */
  readonly status: number | undefined;
  /** The texts of the server for each wrong field. */
  readonly reasons: Record<string, string>;

  constructor(status: number | undefined, answer?: components['schemas']['Problem'] | unknown) {
    super(status ? `The server answered with status ${status}` : 'The server did not answer');
    this.status = status;
    this.kind = status ? kindOf(status) : 'away';
    this.reasons = Object.fromEntries(
      Object.entries(answer && typeof answer === 'object' ? answer : {}).flatMap(([field, reason]) => {
        const text = textOf(reason);
        return text ? [[field, text]] : [];
      }),
    );
  }
}

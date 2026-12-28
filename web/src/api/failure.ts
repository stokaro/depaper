import type { components } from './schema.ts';

/**
 * What went wrong, by what the interface has to do about it:
 *
 * - `away`: no answer, or only one of a proxy. The interface waits for the server, and nobody knows whether it has
 *   made a change.
 * - `signed-out`: the session is over. The user can sign in again and go on.
 * - `forbidden`: the user has not the right.
 * - `missing`: there is no such object, or the user may not see it.
 * - `refused`: a value is wrong. The reasons belong to the fields of the form.
 * - `too-large`: the server, or a proxy in front of it, does not take so much at once. It has changed nothing.
 * - `busy`: the server cannot do it now, and has changed nothing. The same request can succeed later.
 * - `full`: no space on the disk. The transaction of the request has changed nothing.
 * - `broken`: an error of the server.
 */
export type FailureKind =
  'away' | 'signed-out' | 'forbidden' | 'missing' | 'refused' | 'too-large' | 'busy' | 'full' | 'broken';

/** Whether this is the answer of something before a server that does not answer. */
export const isOfGateway = (status: number): boolean => [502, 503, 504].includes(status);

function kindOf(status: number, wait?: number): FailureKind {
  // Depaper names a time when it cannot begin. Without it, the answer comes from a proxy.
  if (status === 503 && wait) return 'busy';
  // A gateway that gives up can name a time too, but it does not know what the server has done.
  if (isOfGateway(status)) return 'away';
  if (status === 401) return 'signed-out';
  if (status === 403) return 'forbidden';
  if (status === 404) return 'missing';
  if (status === 413) return 'too-large';
  if (status === 429) return 'busy';
  if (status === 507) return 'full';
  return status >= 500 ? 'broken' : 'refused';
}

/** The words of a reason. For a list of objects, the server sorts them by position, or puts them below a name. */
export const textOf = (reason: unknown): string => {
  if (typeof reason === 'string') return reason;
  if (!reason || typeof reason !== 'object') return '';
  return Object.values(reason).map(textOf).filter(Boolean).join(' ');
};

/** A request without success. */
export class RequestError extends Error {
  readonly kind: FailureKind;
  /** It is missing when no answer came. */
  readonly status: number | undefined;
  /** The seconds after which the server wants to be asked again, if it has said so. */
  readonly wait: number | undefined;
  /** The texts of the server for each wrong field. */
  readonly reasons: Record<string, string>;
  /** Path of the failed request, without credentials or query values. */
  readonly path: string | undefined;
  /** The whole answer, for an object with parts of its own. */
  readonly answer: unknown;

  constructor(
    status: number | undefined,
    answer?: components['schemas']['Problem'] | unknown,
    headers?: Headers,
    address?: string,
  ) {
    super(status ? `The server answered with status ${status}` : 'The server did not answer');
    this.status = status;
    this.path = address ? new URL(address).pathname : undefined;
    this.wait = Number(headers?.get('Retry-After')) || undefined;
    this.kind = status ? kindOf(status, this.wait) : 'away';
    this.answer = answer;
    this.reasons = Object.fromEntries(
      Object.entries(answer && typeof answer === 'object' ? answer : {}).flatMap(([field, reason]) => {
        const text = textOf(reason);
        return text ? [[field, text]] : [];
      }),
    );
  }
}

/** What can be copied from an error notice for troubleshooting. */
export function requestDetails(error: unknown, fallback: string): string {
  if (!(error instanceof RequestError)) return fallback;
  const reason = Object.values(error.reasons).join(' ') || fallback;
  const request = [error.path, error.status].filter(Boolean).join(' ');
  return request ? `${request}\n${reason}` : reason;
}

/** Whether a question can succeed later. All others have a reason that stays, for example a missing right. */
export const isTemporary = (kind: FailureKind | undefined): boolean =>
  !!kind && ['away', 'busy', 'full', 'broken'].includes(kind);

/** Whether the interface asks again by itself after this. It never repeats a change. */
export const canPass = (error: unknown): boolean => error instanceof RequestError && isTemporary(error.kind);

/** Whether nobody knows what the server has done. */
export const isAway = (error: unknown): boolean => error instanceof RequestError && error.kind === 'away';

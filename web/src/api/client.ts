import createClient from 'openapi-fetch';
import { basePath, readCookie } from '../address.ts';
import type { components, paths } from './schema.ts';

export type Document = components['schemas']['Document'];
export type Name = components['schemas']['Name'];
export type Tag = components['schemas']['Tag'];
export type Myself = components['schemas']['UiSettings'];
type Refusal = components['schemas']['Refusal'];

/** An answer other than success. `reasons` has the texts of the server for each wrong field. */
export class RequestError extends Error {
  readonly status: number;
  readonly reasons: Record<string, string>;

  constructor(status: number, refusal: Refusal | undefined) {
    super(`The server answered with status ${status}`);
    this.status = status;
    this.reasons = Object.fromEntries(
      Object.entries(refusal && typeof refusal === 'object' ? refusal : {}).map(([field, reason]) => [
        field,
        Array.isArray(reason) ? reason.join(' ') : String(reason),
      ]),
    );
  }
}

export const api = createClient<paths>({
  baseUrl: basePath.replace(/\/$/, ''),
  headers: { Accept: 'application/json; version=10' },
});

// The server wants this proof that a change comes from its own page. The token
// can be a new one at any time, so each request reads it.
api.use({
  onRequest({ request }) {
    const token = readCookie('csrftoken');
    if (token && !['GET', 'HEAD', 'OPTIONS'].includes(request.method)) {
      request.headers.set('X-CSRFToken', token);
    }
    return request;
  },
});

/** Returns the body of a successful answer and throws a RequestError for any other. */
export function body<Data>(answer: { data?: Data; error?: unknown; response: Response }): Data {
  if (answer.data === undefined) throw new RequestError(answer.response.status, answer.error as Refusal);
  return answer.data;
}

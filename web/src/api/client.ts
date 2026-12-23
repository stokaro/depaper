import createClient from 'openapi-fetch';
import { basePath, readCookie } from '../address.ts';
import { RequestError } from './failure.ts';
import type { components, paths } from './schema.ts';
import { report } from './server-state.ts';

export { RequestError } from './failure.ts';

export type Document = components['schemas']['Document'];
export type Name = components['schemas']['Name'];
export type Tag = components['schemas']['Tag'];
export type Task = components['schemas']['Task'];
export type Myself = components['schemas']['UiSettings'];

export const api = createClient<paths>({
  baseUrl: basePath.replace(/\/$/, ''),
  headers: { Accept: 'application/json; version=10' },
});

/**
 * The proof that a change comes from a page of the server. The token can be a
 * new one at any time, for example after a sign-in, so each request reads it.
 */
export function changeHeaders(): Record<string, string> {
  const token = readCookie('csrftoken');
  return token ? { 'X-CSRFToken': token } : {};
}

api.use({
  onRequest({ request }) {
    if (['GET', 'HEAD', 'OPTIONS'].includes(request.method)) return;
    for (const [name, value] of Object.entries(changeHeaders())) request.headers.set(name, value);
    return request;
  },
  onResponse({ response }) {
    report(response.ok ? undefined : new RequestError(response.status).kind);
  },
  onError({ error }) {
    // The page has left before the answer came.
    if (error instanceof DOMException && error.name === 'AbortError') return;
    report('away');
    return new RequestError(undefined);
  },
});

/** Returns the body of a successful answer and throws a RequestError for any other. */
export function body<Data>(answer: { data?: Data; error?: unknown; response: Response }): Data {
  if (!answer.response.ok) throw new RequestError(answer.response.status, answer.error);
  return answer.data as Data;
}

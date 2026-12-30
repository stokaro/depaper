import createClient from 'openapi-fetch';
import { basePath, readCookie } from '../address.ts';
import { RequestError } from './failure.ts';
import type { components, paths } from './schema.ts';
import { report } from './server-state.ts';

export { RequestError } from './failure.ts';

type Schemas = components['schemas'];
export type Document = Schemas['Document'];
/** What a field with choices needs from a correspondent, a document type or a tag. */
export type Name = Pick<Schemas['Correspondent'], 'id' | 'name'>;
/** A user has another word for the search: the user name. */
export type Person = Name & { username: string };
export type Tag = Name & Pick<Schemas['Tag'], 'color' | 'text_color' | 'parent' | 'is_inbox_tag'>;
export type CustomField = Schemas['CustomField'];
/** What a document has in a custom field. The type of the field says which of these it can be. */
export type CustomValue = Schemas['DocumentCustomField']['value'];
export type Counts = Schemas['SelectionData'];
export type Myself = Schemas['UiSettings'];
export type Suggestions = Schemas['Suggestions'];
export type ModelSuggestions = Schemas['AISuggestions'];

/**
 * Milliseconds. The server lets a request wait 20 seconds for the database, and a statement can take 30. After this
 * time, silence is a failure too.
 */
export const longestSilence = 60_000;

/**
 * Asks the server, and gives up if no answer begins in this time. Otherwise a question could wait for ever, for
 * example after the computer has changed its network, and nobody would hear that something is wrong. Many questions
 * have a shorter limit of their own. A change has none: nobody could say whether it still arrives.
 */
export async function ask(request: Request, wait = longestSilence): Promise<Response> {
  if (isChange(request)) return fetch(request);
  const limit = new AbortController();
  const end = new DOMException('The server does not answer', 'TimeoutError');
  const timer = setTimeout(() => limit.abort(end), wait);
  try {
    // A file can take longer to arrive, so only the beginning counts. The page can still stop it later.
    return await fetch(request, { signal: AbortSignal.any([request.signal, limit.signal]) });
  } catch (error) {
    // Browsers have different errors for this.
    throw limit.signal.aborted && !request.signal.aborted ? end : error;
  } finally {
    clearTimeout(timer);
  }
}

export const api = createClient<paths>({
  baseUrl: basePath.replace(/\/$/, ''),
  headers: { Accept: 'application/json; version=10' },
  fetch: ask,
});

/**
 * The proof that a change comes from a page of the server. The token can be a
 * new one at any time, for example after a sign-in, so each request reads it.
 */
export function changeHeaders(): Record<string, string> {
  const token = readCookie('csrftoken');
  return token ? { 'X-CSRFToken': token } : {};
}

const needsProof = ({ method }: Request) => !['GET', 'HEAD', 'OPTIONS'].includes(method);
/** These take a question with POST, because a list of IDs or of filters can be too long for an address. */
const questions = ['/api/documents/selection_data/', '/api/documents/counts/'];
const isChange = (request: Request) =>
  needsProof(request) && !questions.some((address) => request.url.endsWith(address));

api.use({
  onRequest({ request }) {
    if (!needsProof(request)) return;
    for (const [name, value] of Object.entries(changeHeaders())) request.headers.set(name, value);
    return request;
  },
  onResponse({ request, response: { ok, status, headers } }) {
    const error = ok ? undefined : new RequestError(status, undefined, headers);
    report(error?.kind, isChange(request), error?.wait);
  },
  onError({ error, request }) {
    // The page has left before the answer came. WebKit has the same error for the end of a time limit.
    const isLimit = request.signal.reason?.name === 'TimeoutError';
    if (error instanceof DOMException && error.name === 'AbortError' && !isLimit) return;
    report('away', isChange(request));
    return new RequestError(undefined);
  },
});

/** Returns the body of a successful answer and throws a RequestError for any other. */
export function body<Data>(answer: { data?: Data; error?: unknown; response: Response }): Data {
  const { ok, status, headers } = answer.response;
  if (!ok) throw new RequestError(status, answer.error, headers, answer.response.url);
  return answer.data as Data;
}

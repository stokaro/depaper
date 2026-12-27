import type { QueryClient } from '@tanstack/react-query';
import { type LoaderFunctionArgs, replace } from 'react-router';
import { api, body, RequestError } from '../api/client.ts';
import type { FailureKind } from '../api/failure.ts';
import { documentQuery, viewsQuery } from '../api/start-queries.ts';
import type { MessageId } from '../text/catalog.ts';

/**
 * The parts of the document page, by their names in the address. Not everybody sees all of them. The address of
 * the permissions opens their dialog.
 */
export const sections = {
  details: 'section-details',
  content: 'section-content',
  preview: 'section-preview',
  notes: 'section-notes',
  history: 'section-history',
  metadata: 'section-metadata',
  duplicates: 'section-duplicates',
  permissions: 'access',
} as const satisfies Record<string, MessageId>;

export type SectionName = keyof typeof sections;

const isSection = (name = ''): name is SectionName => Object.hasOwn(sections, name);

const missing = () => replace('/404');

const isOneOf = (error: unknown, ...kinds: FailureKind[]) =>
  error instanceof RequestError && kinds.includes(error.kind);

function wholeNumber(text: string | undefined): number | undefined {
  return /^\d{1,15}$/.test(text ?? '') ? Number(text) : undefined;
}

/** What the page of a document gets when there is no such document. */
export interface Gone {
  isGone: true;
}

/**
 * Finds the right address of a document. An old version leads to the document
 * that it belongs to. Whether a document does not exist or is hidden from the
 * user looks the same.
 */
export async function findDocument(queries: QueryClient, { params, request }: LoaderFunctionArgs) {
  const id = wholeNumber(params.id);
  if (!id) return missing();
  const { search } = new URL(request.url);
  const { section } = params;
  if (!isSection(section)) return replace(`/documents/${id}/details${search}`);
  const gone = async (): Promise<Gone> => {
    // A list that is open still has this document. The page looks there for the next one.
    await queries.invalidateQueries({ queryKey: ['documents'] });
    return { isGone: true };
  };
  try {
    await queries.ensureQueryData(documentQuery(id));
    return null;
  } catch (error) {
    // The page itself tells about every other failure, and offers to try again.
    if (!isOneOf(error, 'missing')) return null;
  }
  try {
    const answer = await api.GET('/api/documents/{id}/root/', { params: { path: { id } } });
    const { root_id: root } = body(answer);
    return root === id ? await gone() : replace(`/documents/${root}/${section}${search}`);
  } catch (error) {
    // The server answers 403 here for a document that exists and is hidden.
    if (isOneOf(error, 'missing', 'forbidden')) return gone();
    throw error;
  }
}

/** An older address of a saved view, for example `/documents?view=5`. */
export function leadToView({ request }: LoaderFunctionArgs) {
  const { searchParams } = new URL(request.url);
  const id = searchParams.get('view');
  if (id === null) return null;
  searchParams.delete('view');
  const rest = searchParams.toString();
  return replace(`/view/${encodeURIComponent(id)}${rest && `?${rest}`}`);
}

/** Nobody can tell a deleted view from one that is not shared with the user. */
export async function findView(queries: QueryClient, { params }: LoaderFunctionArgs) {
  const id = wholeNumber(params.id);
  if (id === undefined) return missing();
  if (queries.getQueryData(viewsQuery.queryKey)?.has(id)) return null;
  try {
    // Somebody can have shared the view a moment ago.
    const views = await queries.fetchQuery({ ...viewsQuery, staleTime: 0 });
    return views.has(id) ? null : missing();
  } catch {
    // The page itself says what has failed, and offers to try again.
    return null;
  }
}

/** The address on a printed label with an archive serial number. */
export async function findSerialNumber({ params }: LoaderFunctionArgs) {
  const number = wholeNumber(params.number);
  // The number 0 is allowed.
  if (number === undefined) return missing();
  const query = { archive_serial_number: number, page_size: 1 };
  const { results } = body(await api.GET('/api/documents/', { params: { query } }));
  // A server that does not know a filter leaves it out. A label must never open another document.
  const document = results.find(({ archive_serial_number }) => archive_serial_number === number);
  return document ? replace(`/documents/${document.id}/details`) : missing();
}

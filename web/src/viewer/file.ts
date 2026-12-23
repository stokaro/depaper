import { apiAddress } from '../address.ts';
import { api, body, type Document, RequestError } from '../api/client.ts';

/** What a part that shows, opens or prints the file of a document has to know. */
export type FileOf = Pick<Document, 'id' | 'title' | 'mime_type' | 'archived_file_name'>;

const fileAddress = (id: number, action: 'preview' | 'thumb' | 'download') =>
  apiAddress(`/api/documents/${id}/${action}/`);

export const previewAddress = (id: number) => fileAddress(id, 'preview');
export const thumbnailAddress = (id: number) => fileAddress(id, 'thumb');
export const downloadAddress = (id: number) => fileAddress(id, 'download');

/** The address for the viewer of the browser, which looks for the words itself. */
export function previewWithWords(id: number, words: string[]): string {
  const search = words.length ? `#search=${encodeURIComponent(`"${words.join(' ')}"`)}` : '';
  return `${previewAddress(id)}${search}`;
}

/**
 * How the file is shown:
 *
 * - `pages`: PDF.js shows a PDF, or the archive file, which is always a PDF.
 * - `tiff`: the same, after the pictures are put into a PDF.
 * - `picture`: the browser shows it as a picture. It then runs no script of an SVG file and loads nothing for
 *   it.
 * - `text`: as plain text.
 * - `none`: not at all. HTML and mail files belong here, because they could contain anything.
 */
export type Display = 'pages' | 'tiff' | 'picture' | 'text' | 'none';

export function displayOf({ mime_type, archived_file_name }: FileOf): Display {
  if (archived_file_name || mime_type === 'application/pdf') return 'pages';
  if (['text/plain', 'text/csv', 'application/csv'].includes(mime_type)) return 'text';
  if (mime_type === 'image/tiff') return 'tiff';
  return mime_type.startsWith('image/') ? 'picture' : 'none';
}

/** The file has arrived, but nobody can read it. */
export class UnreadableFile extends Error {}

/** Asks for the file with the methods of the API, so that the frame hears of an ended session. */
export async function fetchFile(id: number, signal?: AbortSignal, range?: string): Promise<Response> {
  const answer = await api.GET('/api/documents/{id}/preview/', {
    params: { path: { id } },
    parseAs: 'stream',
    ...(signal && { signal }),
    ...(range && { headers: { Range: range } }),
  });
  // An empty file has no byte that the server could send.
  if (answer.response.status === 416) throw new UnreadableFile();
  body(answer);
  return answer.response;
}

/** The text is longer than a browser can print. */
export class TextTooLong extends Error {}

/**
 * A browser only says that it cannot show a picture. One more request, for a single byte, tells whether the
 * server is away, the session is over or the file is missing. Otherwise the file is the problem.
 */
export async function reasonOfFailure(id: number): Promise<RequestError | UnreadableFile> {
  try {
    const answer = await fetchFile(id, undefined, 'bytes=0-0');
    await answer.body?.cancel();
    return new UnreadableFile();
  } catch (error) {
    return error instanceof RequestError ? error : new RequestError(undefined);
  }
}

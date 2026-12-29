import { apiAddress } from '../address.ts';
import { api, body, type Document, RequestError } from '../api/client.ts';

/** What the server says about the files of a document. */
export type FileOf = Pick<
  Document,
  'id' | 'title' | 'mime_type' | 'archived_file_name' | 'root_document' | 'versions'
> & { displayedVersion?: number };

/** One file that the server has. */
export interface StoredFile {
  /** The document, or a version that is in the trash alone. */
  id: number;
  /**
   * Without it, the server sends the newest version. That can be another one in the next moment, so a part of
   * the interface that asks more than once names it.
   */
  version?: number | undefined;
  /** Page numbers for qpdf belong to the original, even when OCR made an archive copy. */
  original?: boolean;
  /** The bytes that the viewer actually received, before any subsequent refresh. */
  onMark?: (mark: string) => void;
}

/** What a part that shows, opens or prints a file has to know. */
export interface ShownFile extends StoredFile {
  title: string;
  /** The type of the original. */
  type: string;
  hasArchive: boolean;
}

/** Where the user is in the file of a document. A new version of the file opens at the same page. */
export interface Place {
  id: number;
  page: number;
}

/** The file that clients get for a document. The type of the document itself belongs to its first file. */
export function fileOf(document: FileOf): ShownFile {
  const { id, title, mime_type, archived_file_name, root_document, versions } = document;
  // A version in the trash describes itself. Its list has the versions that its document still has.
  const selected = document.displayedVersion;
  const file = selected === undefined ? versions[0] : versions.find((one) => one.id === selected);
  if (root_document === null && file) {
    return { id, title, version: file.id, type: file.mime_type, hasArchive: file.has_archive_version };
  }
  return { id, title, type: mime_type, hasArchive: archived_file_name !== null };
}

/** Versions and documents count together, so no other file has this number. */
export const numberOf = ({ id, version = id }: StoredFile): number => version;

/** Another key means that the user has to see another file, for example when an archive file was made. */
export const keyOf = (file: ShownFile): string => `${numberOf(file)} ${file.type} ${file.hasArchive}`;

const fileAddress = ({ id, version }: StoredFile, action: 'preview' | 'thumb' | 'download') =>
  apiAddress(`/api/documents/${id}/${action}/${version === undefined ? '' : `?version=${version}`}`);

export const previewAddress = (file: StoredFile) => fileAddress(file, 'preview');
export const thumbnailAddress = (file: StoredFile) => fileAddress(file, 'thumb');
export const downloadAddress = (file: StoredFile) => fileAddress(file, 'download');

/** The address for the viewer of the browser, which looks for the words itself. */
export function previewWithWords(file: StoredFile, words: string[]): string {
  const search = words.length ? `#search=${encodeURIComponent(`"${words.join(' ')}"`)}` : '';
  return `${previewAddress(file)}${search}`;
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

export function displayOf({ type, hasArchive }: Pick<ShownFile, 'type' | 'hasArchive'>): Display {
  if (hasArchive || type === 'application/pdf') return 'pages';
  if (['text/plain', 'text/csv', 'application/csv'].includes(type)) return 'text';
  if (type === 'image/tiff') return 'tiff';
  return type.startsWith('image/') ? 'picture' : 'none';
}

/** The file has arrived, but nobody can read it. */
export class UnreadableFile extends Error {}

/** The parts that the server sends now are from another file than the ones before. */
export class ChangedFile extends Error {}

/**
 * The server names the content of a file in this header, see docs/api-resources.md. The ETag is no use here: a
 * new title gives the file another name, and with it another ETag.
 */
export const markOf = (response: Response) => response.headers.get('Depaper-File-Mark');

/** HEAD is available for each GET but has no separate entry in the schema. */
export async function previewMark({ id, version }: StoredFile, signal: AbortSignal) {
  const { response } = await api.GET('/api/documents/{id}/preview/', {
    params: { path: { id }, ...(version !== undefined && { query: { version } }) },
    signal,
    parseAs: 'stream',
    middleware: [{ onRequest: ({ request }) => new Request(request, { method: 'HEAD' }) }],
  });
  return response.ok ? markOf(response) : null;
}

/** Asks for the file with the methods of the API, so that the frame hears of an ended session. */
export async function fetchFile(
  { id, version, original }: StoredFile,
  signal?: AbortSignal,
  range?: string,
): Promise<Response> {
  const answer = await api.GET(original ? '/api/documents/{id}/download/' : '/api/documents/{id}/preview/', {
    params: {
      path: { id },
      query: { ...(version !== undefined && { version }), ...(original && { original }) },
    },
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
export async function reasonOfFailure(file: StoredFile): Promise<RequestError | UnreadableFile> {
  try {
    const answer = await fetchFile(file, undefined, 'bytes=0-0');
    await answer.body?.cancel();
    return new UnreadableFile();
  } catch (error) {
    return error instanceof RequestError ? error : new RequestError(undefined);
  }
}

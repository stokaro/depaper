/**
 * Path below which the server runs, `/` or for example `/paperless/`. The
 * server writes it into the <base> element of index.html.
 */
export const basePath = new URL(document.baseURI).pathname;

/** Address of a page that the server itself writes, for example `accounts/logout/`. */
export function pageAddress(path: string): string {
  return `${basePath.replace(/\/$/, '')}/${path}`;
}

/** The page of the server for the sign-in. It leads to `next` afterward, an address with its path below the server. */
export const signInAddress = (next: string): string =>
  pageAddress(`accounts/login/?next=${encodeURIComponent(next)}`);

const cookiePrefix = () =>
  document.querySelector('meta[name="cookie-prefix"]')?.getAttribute('content') ?? '';

/**
 * Value of a cookie of the server. PAPERLESS_COOKIE_PREFIX stands in front of
 * the names, so that two installations on one host do not disturb each other.
 */
export function readCookie(name: string): string | undefined {
  const start = `${cookiePrefix()}${name}=`;
  const cookie = document.cookie.split('; ').find((candidate) => candidate.startsWith(start));
  return cookie?.slice(start.length);
}

/** The server clears this marker as soon as the browser can save the attachment. */
export function markDownload(id: string, waiting: boolean): void {
  const name = `${cookiePrefix()}depaper_download_${id}`;
  const value = waiting ? '1' : '; Max-Age=0';
  const secure = location.protocol === 'https:' ? '; Secure' : '';
  // biome-ignore lint/suspicious/noDocumentCookie: the other way needs a page with HTTPS
  document.cookie = `${name}=${value}; Path=/; SameSite=Lax${secure}`;
}

export function apiAddress(path: `/api/${string}`): string {
  return `${basePath.replace(/\/$/, '')}${path}`;
}

/** Reads the cookie with which the server says something once, and removes it. */
export function takeServerNotice(): string | undefined {
  const name = 'depaper_notice';
  const notice = readCookie(name);
  // biome-ignore lint/suspicious/noDocumentCookie: the other way needs a page with HTTPS
  if (notice) document.cookie = `${cookiePrefix()}${name}=; Path=/; Max-Age=0; SameSite=Lax`;
  return notice;
}

/** The guide of Depaper. It gets its own site with the first release. */
export const documentation = 'https://github.com/stokaro/depaper/blob/main/docs/README.md';

/** The language for the names of files, with everything that a template can use. */
export const templateHelp = 'https://github.com/stokaro/depaper/blob/main/docs/file-names.md';

/** The settings that an administrator can change on a page, with their variables. */
export function configurationHelp(name: string): string {
  const help = 'https://github.com/stokaro/depaper/blob/main/docs/settings.md#';
  if (name.startsWith('app_')) return help + 'title-and-logo';
  if (name.startsWith('remote_ocr_')) return help + 'external-ocr';
  if (name.startsWith('barcode')) return help + 'barcodes';
  if (name.startsWith('ai_') || name.startsWith('llm_')) return help + 'ai';
  return help + 'text-recognition';
}

/** What a text of a workflow can use. */
export const placeholderHelp = 'https://github.com/stokaro/depaper/blob/main/docs/workflows.md#placeholders';

/** The task that builds a planned function. */
export const issueAddress = (number: number) => `https://github.com/stokaro/depaper/issues/${number}`;

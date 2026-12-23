/**
 * Path below which the server runs, `/` or for example `/paperless/`. The
 * server writes it into the <base> element of index.html.
 */
export const basePath = new URL(document.baseURI).pathname;

/** Address of a page that the server itself writes, for example `accounts/logout/`. */
export function pageAddress(path: string): string {
  return `${basePath.replace(/\/$/, '')}/${path}`;
}

/**
 * Value of a cookie of the server. PAPERLESS_COOKIE_PREFIX stands in front of
 * the names, so that two installations on one host do not disturb each other.
 */
export function readCookie(name: string): string | undefined {
  const prefix = document.querySelector('meta[name="cookie-prefix"]')?.getAttribute('content') ?? '';
  const start = `${prefix}${name}=`;
  const cookie = document.cookie.split('; ').find((candidate) => candidate.startsWith(start));
  return cookie?.slice(start.length);
}

export function apiAddress(path: `/api/${string}`): string {
  return `${basePath.replace(/\/$/, '')}${path}`;
}

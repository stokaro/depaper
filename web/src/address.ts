/**
 * Path below which the server runs, `/` or for example `/paperless/`. The
 * server writes it into the <base> element of index.html.
 */
export const basePath = new URL(document.baseURI).pathname;

export function apiAddress(path: `/api/${string}`): string {
  return `${basePath.replace(/\/$/, '')}${path}`;
}

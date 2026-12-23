import type { QueryClient } from '@tanstack/react-query';
import { pageAddress } from './address.ts';
import { RequestError } from './api/client.ts';
import { type Myself, myselfQuery } from './api/queries.ts';

/**
 * Asks who the user is, before the interface starts, because the language is
 * part of the answer. Leaves the interface when the session is over. Without
 * an answer the interface still starts, and each page tells about the failure.
 */
export async function loadMyself(queries: QueryClient): Promise<Myself | undefined> {
  try {
    return await queries.fetchQuery(myselfQuery);
  } catch (error) {
    if (error instanceof RequestError && error.status === 401) {
      const here = `${location.pathname}${location.search}`;
      location.replace(pageAddress(`accounts/login/?next=${encodeURIComponent(here)}`));
      return new Promise(() => {});
    }
    return undefined;
  }
}

/** The languages for the texts: the one that the user has chosen, then the ones of the browser. */
export function wantedLanguages(chosen: unknown, browser: readonly string[]): string[] {
  if (typeof chosen !== 'string' || !chosen) return [...browser];
  try {
    return [...Intl.getCanonicalLocales(chosen), ...browser];
  } catch {
    return [...browser];
  }
}

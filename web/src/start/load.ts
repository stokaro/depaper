import { MutationCache, type Query, QueryCache, QueryClient } from '@tanstack/react-query';
import { pageAddress, readCookie } from '../address.ts';
import { api, body, type Myself, RequestError } from '../api/client.ts';
import { myselfQuery } from '../api/queries.ts';
import { isCalm, isShortFailure, report, subscribeToBack } from '../api/server-state.ts';
import { PreferenceStore } from '../preferences/store.ts';
import { readPreference } from '../preferences/table.ts';
import { loadLanguage } from '../text/load.ts';
import { LanguageStore } from '../text/store.ts';
import type { App } from './app.tsx';

/** The user while the server has not said who it is. Nothing is allowed. */
const nobody: Myself = {
  user: { id: 0, username: '', groups: [], is_staff: false, is_superuser: false },
  settings: {},
  permissions: [],
};

/** How often a question is repeated. */
function attemptsFor({ kind, wait }: RequestError): number {
  if (kind === 'broken') return 2;
  // Later, `watchServer()` repeats it with longer pauses, and the page says that it has failed.
  if (kind === 'away' && !isShortFailure()) return 0;
  if (kind === 'away' && !wait) return 2;
  // Nobody waits longer without a word, and more questions make a busy server slower.
  return (kind === 'away' || kind === 'busy') && wait && wait <= 10 ? 1 : 0;
}

export function createQueries(): QueryClient {
  // After a refusal, the rights of the user can be other ones, and the controls must follow.
  const readRights = (error: Error, query?: Query<unknown, unknown, unknown>) => {
    if (query?.queryKey[0] === myselfQuery.queryKey[0]) return;
    if (error instanceof RequestError && error.kind === 'forbidden')
      queries.invalidateQueries({ queryKey: myselfQuery.queryKey });
  };
  const queries: QueryClient = new QueryClient({
    queryCache: new QueryCache({ onError: readRights }),
    mutationCache: new MutationCache({
      onError: (error) => {
        readRights(error);
        // A save can ask for something first, and the session has ended there. The change is lost all the same.
        if (error instanceof RequestError && error.kind === 'signed-out') report(error.kind, true);
      },
    }),
    defaultOptions: {
      queries: {
        // An answer that names a reason does not change when it is asked for again.
        retry: (attempts, error) => error instanceof RequestError && attempts < attemptsFor(error),
        retryDelay: (attempts, error) =>
          1000 * ((error instanceof RequestError && error.wait) || 2 ** attempts),
        // The browser can call itself offline and still reach a server in the same house.
        networkMode: 'always',
      },
      mutations: { networkMode: 'always' },
    },
  });
  return queries;
}

/** One tab at a time. Browsers know locks only on pages with HTTPS and on localhost. */
const lock = <Result>(step: () => Promise<Result>): Promise<Result> =>
  navigator.locks ? navigator.locks.request('depaper-preferences', step) : step();

/** Tells the other tabs of this browser what they cannot see themselves. */
export const tabs = new BroadcastChannel(`depaper ${pageAddress('')}`);
export type TabMessage = 'preferences-changed' | 'signed-in';

/** Ends when a request without an answer can be sent again. */
const whenBack = (): Promise<void> =>
  new Promise((done) => {
    if (isCalm()) return done();
    const stop = subscribeToBack(() => {
      stop();
      done();
    });
  });

function leaveForSignIn(): Promise<never> {
  const here = `${location.pathname}${location.search}${location.hash}`;
  location.replace(pageAddress(`accounts/login/?next=${encodeURIComponent(here)}`));
  return new Promise(() => {});
}

/**
 * Asks who the user is, before anything is visible, because the language, the
 * colors and the rights are part of the answer. Without a session it leaves
 * the interface.
 */
export async function loadApp(queries: QueryClient): Promise<Omit<App, 'live' | 'uploads'>> {
  let myself = nobody;
  let failure: RequestError | undefined;
  try {
    myself = await queries.fetchQuery(myselfQuery);
  } catch (error) {
    failure = error instanceof RequestError ? error : new RequestError(undefined);
    if (failure.kind === 'signed-out') return leaveForSignIn();
  }
  const canSave = !failure && myself.permissions.includes('add_uisettings');
  const preferences = new PreferenceStore(
    myself.settings,
    canSave,
    {
      read: async () => (await queries.fetchQuery({ ...myselfQuery, staleTime: 0 })).settings,
      write: async (settings) => {
        // The request goes on when the user leaves. Browsers allow that up to 64 KiB.
        const keepalive = new Blob([JSON.stringify(settings)]).size < 60_000;
        body(await api.POST('/api/ui_settings/', { body: { settings }, keepalive }));
        tabs.postMessage('preferences-changed' satisfies TabMessage);
      },
      isUnanswered: (error) => error instanceof RequestError && error.kind === 'away',
      whenBack,
    },
    lock,
  );
  window.addEventListener('beforeunload', (event) => preferences.hasUnsent() && event.preventDefault());
  // VITE_LANGUAGE is for the work on the interface, see README.md.
  const { VITE_LANGUAGE } = import.meta.env;
  const wishes = () => ({
    chosen: readPreference(preferences.current(), 'language'),
    // Without a stored language, the page can have the one of the cookie, for example from another user. Who
    // chooses the language of the browser then stores nothing new, and still wants another language.
    cookie: preferences.hasChosen('language') ? undefined : readCookie('django_language'),
    browser: navigator.languages,
  });
  let wished = wishes();
  const first = await loadLanguage({ ...wished, chosen: VITE_LANGUAGE ?? wished.chosen });
  const language = new LanguageStore(first, loadLanguage);
  preferences.subscribe(() => {
    const next = wishes();
    if (next.chosen === wished.chosen && next.cookie === wished.cookie) return;
    wished = next;
    void language.change(next);
  });
  return { myself, failure, preferences, language, queries };
}

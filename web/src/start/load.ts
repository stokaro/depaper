import { MutationCache, type Query, QueryCache, QueryClient } from '@tanstack/react-query';
import { pageAddress, readCookie, signInAddress } from '../address.ts';
import { api, body, type Myself, RequestError } from '../api/client.ts';
import { isTemporary } from '../api/failure.ts';
import { isShortFailure, report, whenBack } from '../api/server-state.ts';
import { myselfQuery } from '../api/start-queries.ts';
import { beginOpen, forgetOpen } from '../documents/open/kept.ts';
import { notify } from '../notices/store.ts';
import { PreferenceStore } from '../preferences/store.ts';
import { readPreference } from '../preferences/table.ts';
import { startLanguage } from '../text/load.ts';
import { hasUnsentWork } from '../trash/work.ts';
import type { App } from './app.tsx';

/** The user while the server has not said who it is. Nothing is allowed. */
const nobody: Myself = {
  user: { id: 0, username: '', groups: [], is_staff: false, is_superuser: false },
  settings: {},
  permissions: [],
};

/** How often a query repeats a question before the page says that it has failed. Then `watchServer()` asks again. */
function attemptsFor({ kind, wait = 0 }: RequestError): number {
  if (!isTemporary(kind) || !isShortFailure()) return 0;
  // Nobody waits longer without a word.
  if (wait > 10) return 0;
  return wait ? 1 : 2;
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
export type TabMessage = 'preferences-changed' | 'signed-in' | 'signed-out';

function leaveForSignIn(): Promise<never> {
  const here = `${location.pathname}${location.search}${location.hash}`;
  location.replace(signInAddress(here));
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
    if (failure.kind === 'forbidden') forgetOpen();
    if (failure.kind === 'signed-out') return leaveForSignIn();
  }
  // Another user can have worked in this tab before. Nothing of that may appear, so this comes before the page.
  if (!failure) beginOpen(myself.user.id);
  const canSave = !failure && myself.permissions.includes('add_uisettings');
  // Start before the first click. A user can change the sidebar and leave before
  // the version button loads. The user's first save must read the marker too.
  const first =
    canSave &&
    myself.settings.depaper_version &&
    !readPreference(myself.settings, 'whats_new.last_seen_version');
  const visit =
    first &&
    lock(async () => {
      body(await api.POST('/api/ui_settings/first_visit/', { body: {}, keepalive: true }));
      tabs.postMessage('preferences-changed' satisfies TabMessage);
    }).catch(() => {
      // A missing marker is retried at the next start. Never block sign-in on it.
    });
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
    async (step) => {
      await visit;
      return lock(step);
    },
  );
  window.addEventListener('beforeunload', (event) => preferences.hasUnsent() && event.preventDefault());
  window.addEventListener('beforeunload', (event) => hasUnsentWork() && event.preventDefault());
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
  const language = await startLanguage({ ...wished, chosen: VITE_LANGUAGE ?? wished.chosen });
  preferences.subscribe(() => {
    const next = wishes();
    if (next.chosen === wished.chosen && next.cookie === wished.cookie) return;
    wished = next;
    language.change(next).catch(() => {
      if (next === wished) notify({ kind: 'alarm', text: language.current().text('language-failed') });
    });
  });
  return { myself, failure, preferences, language, queries };
}

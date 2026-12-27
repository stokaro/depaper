import { type QueryClient, useQuery } from '@tanstack/react-query';
import { createContext, type ReactNode, useContext, useSyncExternalStore } from 'react';
import { pageAddress } from '../address.ts';
import type { Myself, RequestError } from '../api/client.ts';
import { myselfQuery } from '../api/start-queries.ts';
import type { PreferenceStore } from '../preferences/store.ts';
import { type Preference, type PreferenceValue, readPreference } from '../preferences/table.ts';
import type { LanguageStore } from '../text/store.ts';
import type { UploadStore } from '../uploads/store.ts';
import type { Live } from './live.ts';

/** What is known before the first page appears. */
export interface App {
  /** Who the user was at the start. `useMyself` has the newest answer. */
  myself: Myself;
  /** Why the server did not say who the user is. Then the interface shows only its frame. */
  failure: RequestError | undefined;
  preferences: PreferenceStore;
  language: LanguageStore;
  queries: QueryClient;
  live: Live;
  /** The files that go to the server from here. */
  uploads: UploadStore;
}

const AppContext = createContext<App | undefined>(undefined);

export function AppProvider({ app, children }: { app: App; children: ReactNode }) {
  return <AppContext value={app}>{children}</AppContext>;
}

export function useApp(): App {
  const app = useContext(AppContext);
  if (!app) throw new Error('This part needs AppProvider');
  return app;
}

/** Who the user is and what the user may do. */
export function useMyself(): Myself {
  const { myself, failure } = useApp();
  return useQuery({ ...myselfQuery, enabled: !failure }).data ?? myself;
}

export function usePreference<Name extends Preference>(name: Name): PreferenceValue<Name> {
  const { preferences } = useApp();
  return readPreference(useSyncExternalStore(preferences.subscribe, preferences.current), name);
}

/** The name and the logo that an administrator has given to the installation. */
export function useAppearance(): { title: string | undefined; logo: string | undefined } {
  const { settings } = useMyself();
  const text = (value: unknown) => (typeof value === 'string' && value ? value : undefined);
  const logo = text(settings.app_logo);
  return {
    title: text(settings.app_title),
    logo: logo?.startsWith('/') ? pageAddress(logo.slice(1)) : logo,
  };
}

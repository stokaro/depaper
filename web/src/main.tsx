import '@fontsource-variable/commissioner/wght.css';
import './styles/tokens.css';
import './styles/base.css';
import { QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { RouterProvider } from 'react-router/dom';
import { followVisibleArea } from './frame/visible-area.ts';
import { createRouter } from './pages/router.tsx';
import { RouterContext } from './parts/here.ts';
import { applyTheme } from './preferences/theme.ts';
import { AppProvider } from './start/app.tsx';
import { startLive } from './start/live.ts';
import { createQueries, loadApp } from './start/load.ts';
import { NoAccess } from './start/no-access.tsx';
import { startRefresh } from './start/refresh.ts';
import { watchServer } from './start/watch.ts';
import { LanguageProvider } from './text/language.tsx';
import { startUploads } from './uploads/start.ts';

const loaded = { ...(await loadApp(createQueries())), live: startLive() };
const { lists: loadLists } = startRefresh(loaded.queries, loaded.live);
const app = { ...loaded, uploads: startUploads(loaded, loadLists) };
const { language, preferences, queries } = app;
const applyLanguage = () => {
  const { locale, direction } = language.current();
  document.documentElement.lang = locale;
  document.documentElement.dir = direction;
};
applyLanguage();
language.subscribe(applyLanguage);
applyTheme(preferences.current());
preferences.subscribe(() => applyTheme(preferences.current()));
followVisibleArea();
const mayEnter = app.failure?.kind !== 'forbidden';
if (mayEnter) watchServer(app);
const router = mayEnter ? createRouter(app) : undefined;

const root = document.getElementById('root');
if (!root) throw new Error('index.html has no element with the ID root');
createRoot(root).render(
  <StrictMode>
    <LanguageProvider store={language}>
      <QueryClientProvider client={queries}>
        <AppProvider app={app}>
          {router ? (
            <RouterContext value={router}>
              <RouterProvider router={router} />
            </RouterContext>
          ) : (
            <NoAccess />
          )}
        </AppProvider>
      </QueryClientProvider>
    </LanguageProvider>
  </StrictMode>,
);

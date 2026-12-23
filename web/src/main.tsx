import '@fontsource-variable/commissioner/wght.css';
import './styles/tokens.css';
import './styles/base.css';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { RouterProvider } from 'react-router/dom';
import { RequestError } from './api/client.ts';
import { createRouter } from './router.tsx';
import { loadMyself, wantedLanguages } from './session.ts';
import { LanguageProvider } from './text/language.tsx';
import { loadLanguage } from './text/load.ts';

const queries = new QueryClient({
  defaultOptions: {
    queries: {
      // An answer that names a reason does not change when it is asked for again.
      retry: (attempts, error) => !(error instanceof RequestError && error.status < 500) && attempts < 2,
    },
  },
});

// VITE_LANGUAGE is for the work on the interface, see README.md.
const { VITE_LANGUAGE } = import.meta.env;
const myself = await loadMyself(queries);
const wanted = wantedLanguages(myself?.settings.language, navigator.languages);
const language = await loadLanguage(VITE_LANGUAGE ? [VITE_LANGUAGE] : wanted);
document.documentElement.lang = language.code;
document.documentElement.dir = language.direction;

const root = document.getElementById('root');
if (!root) throw new Error('index.html has no element with the ID root');
createRoot(root).render(
  <StrictMode>
    <LanguageProvider language={language}>
      <QueryClientProvider client={queries}>
        <RouterProvider router={createRouter()} />
      </QueryClientProvider>
    </LanguageProvider>
  </StrictMode>,
);

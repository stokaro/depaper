import { createBrowserRouter, redirect } from 'react-router';
import { basePath } from './address.ts';
import { DashboardPage } from './dashboard-page.tsx';
import { DocumentListPage } from './documents/list-page.tsx';
import { FailurePage } from './failure-page.tsx';
import { Frame } from './frame.tsx';
import { Loading } from './parts/loading.tsx';

export const createRouter = () =>
  createBrowserRouter(
    [
      {
        element: <Frame />,
        hydrateFallbackElement: <Loading />,
        errorElement: <FailurePage />,
        children: [
          {
            // The frame stays when a page fails.
            errorElement: <FailurePage />,
            children: [
              { index: true, loader: () => redirect('/dashboard') },
              { path: 'dashboard', element: <DashboardPage /> },
              { path: 'documents', element: <DocumentListPage /> },
              { path: 'documents/:id', loader: ({ params }) => redirect(`/documents/${params.id}/details`) },
              {
                path: 'documents/:id/:section',
                lazy: async () => ({
                  Component: (await import('./documents/document-page.tsx')).DocumentPage,
                }),
              },
            ],
          },
        ],
      },
    ],
    { basename: basePath },
  );

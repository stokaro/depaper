import { createBrowserRouter, type LoaderFunctionArgs, type RouteObject, replace } from 'react-router';
import { basePath } from '../address.ts';
import { myselfQuery } from '../api/queries.ts';
import { Frame } from '../frame/frame.tsx';
import { notify } from '../notices/store.ts';
import { Loading } from '../parts/loading.tsx';
import type { App } from '../start/app.tsx';
import { DashboardPage } from './dashboard-page.tsx';
import { findDocument, findSerialNumber } from './documents.ts';
import { FailurePage } from './failure-page.tsx';
import { MissingPage } from './missing-page.tsx';
import { PlannedPage } from './planned-page.tsx';
import { SignedInPage } from './signed-in-page.tsx';
import { isOpen, olderAddresses, type Page, pages } from './table.ts';

type Loader = (args: LoaderFunctionArgs) => Promise<Response | null> | Response | null;

/** The pages that exist. Every other page of the table is planned. */
const ready: Record<string, RouteObject> = {
  dashboard: { element: <DashboardPage /> },
  documents: {
    lazy: async () => ({ Component: (await import('../documents/list-page.tsx')).DocumentListPage }),
  },
};

/** All common parts on one page, for contributors and tests. A release does not have it. */
const gallery: RouteObject[] =
  import.meta.env.MODE === 'production'
    ? []
    : [
        {
          path: 'parts',
          lazy: async () => ({ Component: (await import('../parts/gallery-page.tsx')).GalleryPage }),
        },
      ];

export function createRouter({ queries, myself: first, failure, language }: App) {
  /** Leads a user without the right to the dashboard. The server refuses the data in any case. */
  const guarded =
    (page: Page, loader?: Loader): Loader =>
    (args) => {
      // The frame then shows what is wrong, at the address that the user has asked for.
      if (failure) return null;
      const myself = queries.getQueryData(myselfQuery.queryKey) ?? first;
      if (isOpen(page, myself)) return loader?.(args) ?? null;
      const name = language.text(page.name);
      notify({ kind: 'alarm', text: language.text('no-right-for-page', { page: name }) });
      return replace('/dashboard');
    };

  const pageRoute = (page: Page, path = page.path): RouteObject =>
    page.planned
      ? {
          path,
          loader: guarded(page),
          element: <PlannedPage page={{ ...page, planned: page.planned }} />,
        }
      : ({ path, loader: guarded(page), ...ready[page.path] } as RouteObject);

  const routes = pages.flatMap((page): RouteObject[] => {
    if (!page.parts) return [pageRoute(page)];
    const firstPart: Loader = () => {
      const myself = queries.getQueryData(myselfQuery.queryKey) ?? first;
      const part = page.parts?.find((candidate) => isOpen(candidate, myself));
      return replace(`/${page.path}/${part?.path}`);
    };
    return [
      { path: page.path, loader: guarded(page, firstPart), element: null },
      ...page.parts.map((part) => pageRoute(part, `${page.path}/${part.path}`)),
    ];
  });

  const view = { rights: ['view_document' as const], name: 'title-documents' as const, path: '' };
  const documentRoute = {
    lazy: async () => ({ Component: (await import('../documents/document-page.tsx')).DocumentPage }),
    loader: guarded(view, (args) => findDocument(queries, args)),
  };
  const savedView: Page & { planned: number } = {
    path: 'view',
    name: 'title-saved-view',
    rights: ['view_savedview'],
    planned: 154,
  };
  const settings = pages.find(({ path }) => path === 'settings') as Page;

  const older = Object.entries(olderAddresses).map(([path, target]) => ({
    path,
    loader: ({ request }: LoaderFunctionArgs) => replace(target + new URL(request.url).search),
  }));

  return createBrowserRouter(
    [
      { path: 'signed-in', element: <SignedInPage /> },
      {
        element: <Frame />,
        hydrateFallbackElement: <Loading />,
        errorElement: <FailurePage />,
        children: [
          {
            // The frame stays when a page fails.
            errorElement: <FailurePage />,
            children: [
              { index: true, loader: () => replace('/dashboard') },
              ...routes,
              { path: 'documents/:id/:section?', ...documentRoute },
              { path: 'asn/:number', loader: guarded(view, findSerialNumber), element: null },
              pageRoute(savedView, 'view/:id'),
              // The sections of the settings are open for everybody who can use the interface (#163).
              pageRoute({ ...settings, rights: ['view_uisettings'] }, 'settings/:section'),
              ...older,
              {
                path: 'documentproperties/:section',
                loader: ({ params }) => replace(olderAddresses[params.section ?? ''] ?? '/attributes'),
              },
              { path: '404', element: <MissingPage /> },
              ...gallery,
              { path: '*', loader: () => replace('/404') },
            ],
          },
        ],
      },
    ],
    { basename: basePath },
  );
}

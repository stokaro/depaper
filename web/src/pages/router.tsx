import { createBrowserRouter, type LoaderFunctionArgs, type RouteObject, replace } from 'react-router';
import { basePath } from '../address.ts';
import { myselfQuery } from '../api/start-queries.ts';
import type { LabelKind } from '../attributes/kinds.ts';
import { Frame } from '../frame/frame.tsx';
import { notify } from '../notices/store.ts';
import { Loading } from '../parts/loading.tsx';
import type { App } from '../start/app.tsx';
import { isConfigurationSection } from './configuration.ts';
import type { Gone } from './documents.ts';
import { FailurePage } from './failure-page.tsx';
import { isSettingsSection } from './settings.ts';
import { isOpen, olderAddresses, type Page, pages } from './table.ts';

type Loader = (args: LoaderFunctionArgs) => Promise<Response | Gone | null> | Response | null;

/** Only the addresses that need a document or saved view load their lookups. */
const documents = () => import('./documents.ts');

/** An older address of a saved view, for example `/documents?view=5`. */
function leadToView({ request }: LoaderFunctionArgs) {
  const { searchParams } = new URL(request.url);
  const id = searchParams.get('view');
  if (id === null) return null;
  searchParams.delete('view');
  const rest = searchParams.toString();
  return replace(`/view/${encodeURIComponent(id)}${rest && `?${rest}`}`);
}

/** An address can have a query, such as the number of a page of a list. */
const replaceKeepingQuery = (request: Request, target: string) =>
  replace(target + new URL(request.url).search);

/**
 * Whether a list is open does not depend on its filters. Without a loader on the way, the list follows a filter
 * at once. Otherwise React may wait, and the page gets the next key too early.
 */
const withoutFilters: RouteObject['shouldRevalidate'] = ({ currentUrl, nextUrl, defaultShouldRevalidate }) =>
  defaultShouldRevalidate &&
  (currentUrl.pathname !== nextUrl.pathname || currentUrl.search === nextUrl.search);

/** Each kind has its own page, so that the filter and the choice of one do not stay for the next one. */
const labels = (kind: LabelKind): RouteObject => ({
  lazy: async () => {
    const { LabelsPage } = await import('../attributes/labels-page.tsx');
    return { element: <LabelsPage key={kind} kind={kind} /> };
  },
  shouldRevalidate: withoutFilters,
});

/** The pages that exist, by their whole address, for example `attributes/tags`. All others are planned. */
const ready: Record<string, RouteObject> = {
  dashboard: {
    lazy: async () => ({ Component: (await import('../dashboard/dashboard-page.tsx')).DashboardPage }),
  },
  documents: {
    lazy: async () => ({ Component: (await import('../documents/list-page.tsx')).PlainListPage }),
    shouldRevalidate: withoutFilters,
  },
  'attributes/tags': labels('tags'),
  'attributes/correspondents': labels('correspondents'),
  'attributes/documenttypes': labels('document_types'),
  'attributes/storagepaths': labels('storage_paths'),
  'attributes/customfields': {
    lazy: async () => ({ Component: (await import('../custom-fields/fields-page.tsx')).FieldsPage }),
    shouldRevalidate: withoutFilters,
  },
  savedviews: {
    lazy: async () => ({ Component: (await import('../views/manage-page.tsx')).ManagePage }),
  },
  settings: {
    lazy: async () => ({ Component: (await import('../settings/settings-page.tsx')).SettingsPage }),
  },
  logs: {
    lazy: async () => ({ Component: (await import('../logs/logs-page.tsx')).LogsPage }),
    shouldRevalidate: withoutFilters,
  },
  config: {
    lazy: async () => ({
      Component: (await import('../configuration/configuration-page.tsx')).ConfigurationPage,
    }),
  },
  tasks: {
    lazy: async () => ({ Component: (await import('../tasks/tasks-page.tsx')).TasksPage }),
    shouldRevalidate: withoutFilters,
  },
  mail: {
    lazy: async () => ({ Component: (await import('../mail/mail-page.tsx')).MailPage }),
  },
  'ocr-templates': {
    lazy: async () => ({ Component: (await import('../forms/forms-page.tsx')).FormsPage }),
  },
  workflows: {
    lazy: async () => ({ Component: (await import('../workflows/workflows-page.tsx')).WorkflowsPage }),
  },
  usersgroups: {
    lazy: async () => ({ Component: (await import('../accounts/accounts-page.tsx')).AccountsPage }),
  },
  'share-links': {
    lazy: async () => ({ Component: (await import('../shares/links-page.tsx')).ShareLinksPage }),
    shouldRevalidate: withoutFilters,
  },
  trash: {
    lazy: async () => ({ Component: (await import('../trash/trash-page.tsx')).TrashPage }),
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
      const name = language.current().text(page.name);
      notify({ kind: 'alarm', text: language.current().text('no-right-for-page', { page: name }) });
      return replace('/dashboard');
    };

  const missing = new Set(Object.keys(ready));
  const pageRoute = (page: Page, path = page.path): RouteObject => {
    const { planned } = page;
    if (planned) {
      return {
        path,
        loader: guarded(page),
        lazy: async () => {
          const { PlannedPage } = await import('./planned-page.tsx');
          return { element: <PlannedPage page={{ ...page, planned }} /> };
        },
      };
    }
    if (!missing.delete(path))
      throw new Error(`The page ${path} is not planned, but "ready" does not have it.`);
    return { path, loader: guarded(page), ...ready[path] } as RouteObject;
  };

  /**
   * The navigation leads to the address without a part, and only a user with the right to change the settings
   * finds it there. The parts are open for everybody who can use the interface.
   */
  const settingsLoader =
    (page: Page): Loader =>
    (args) => {
      const { section } = args.params;
      if (section === undefined) return guarded(page)(args);
      const toFirst: Loader = () => (isSettingsSection(section) ? null : replace(`/${page.path}/general`));
      return guarded({ ...page, rights: ['view_uisettings'] }, toFirst)(args);
    };

  const routes = pages.flatMap((page): RouteObject[] => {
    // One route for all parts, so that the form with its entries stays when another part opens.
    if (page.path === 'settings')
      return [{ ...pageRoute(page), path: 'settings/:section?', loader: settingsLoader(page) }];
    if (page.path === 'config') {
      const toFirst: Loader = ({ params: { section } }) =>
        section === undefined || isConfigurationSection(section) ? null : replace(`/${page.path}/general`);
      return [{ ...pageRoute(page), path: 'config/:section?', loader: guarded(page, toFirst) }];
    }
    if (page.path === 'documents') return [{ ...pageRoute(page), loader: guarded(page, leadToView) }];
    if (!page.parts) return [pageRoute(page)];
    const firstPart: Loader = ({ request }) => {
      const myself = queries.getQueryData(myselfQuery.queryKey) ?? first;
      const part = page.parts?.find((candidate) => isOpen(candidate, myself));
      return replaceKeepingQuery(request, `/${page.path}/${part?.path}`);
    };
    const toFirst = guarded(page, firstPart);
    /** A part that this user may not see leads to one that is open, if there is one. */
    const partRoute = (part: Page): RouteObject => {
      const route = pageRoute(part, `${page.path}/${part.path}`);
      const loader: Loader = (args) => {
        const myself = queries.getQueryData(myselfQuery.queryKey) ?? first;
        return isOpen(part, myself) ? guarded(part)(args) : toFirst(args);
      };
      return { ...route, loader } as RouteObject;
    };
    return [
      { path: page.path, loader: toFirst, element: null },
      ...page.parts.map(partRoute),
      { path: `${page.path}/*`, loader: toFirst, element: null },
    ];
  });

  const view = { rights: ['view_document' as const], name: 'title-documents' as const, path: '' };
  const documentRoute = {
    lazy: async () => ({ Component: (await import('../documents/document-page.tsx')).DocumentPage }),
    loader: guarded(view, async (args) => (await documents()).findDocument(queries, args)),
  };
  const savedView: Page = {
    path: 'view',
    name: 'title-saved-view',
    rights: ['view_savedview'],
    alsoNeeds: 'view_document',
  };
  const viewRoute = {
    lazy: async () => ({ Component: (await import('../views/view-page.tsx')).ViewPage }),
    loader: guarded(savedView, async (args) => (await documents()).findView(queries, args)),
    shouldRevalidate: withoutFilters,
  };

  const older = Object.entries(olderAddresses).map(([path, target]) => ({
    path,
    loader: ({ request }: LoaderFunctionArgs) => replaceKeepingQuery(request, target),
  }));

  const router = createBrowserRouter(
    [
      {
        path: 'signed-in',
        lazy: async () => ({ Component: (await import('./signed-in-page.tsx')).SignedInPage }),
        hydrateFallbackElement: <Loading />,
      },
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
              {
                path: 'asn/:number',
                loader: guarded(view, async (args) => (await documents()).findSerialNumber(args)),
                element: null,
              },
              { path: 'view/:id', ...viewRoute },
              ...older,
              {
                path: 'documentproperties/:section',
                loader: ({ request, params: { section = '' } }) =>
                  replaceKeepingQuery(
                    request,
                    (Object.hasOwn(olderAddresses, section) && olderAddresses[section]) || '/attributes',
                  ),
              },
              {
                path: '404',
                lazy: async () => ({ Component: (await import('./missing-page.tsx')).MissingPage }),
              },
              ...gallery,
              { path: '*', loader: () => replace('/404') },
            ],
          },
        ],
      },
    ],
    { basename: basePath },
  );
  // Without this, a wrong name would give an empty page and no error.
  if (missing.size > 0) throw new Error(`"ready" has unknown or planned pages: ${[...missing].join(', ')}.`);
  return router;
}

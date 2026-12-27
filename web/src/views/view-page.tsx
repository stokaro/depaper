import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import { Navigate, useNavigate, useParams, useSearchParams } from 'react-router';
import { viewsQuery } from '../api/queries.ts';
import { DisplayContext } from '../documents/display.ts';
import { pageFrom, searchText, withPage } from '../documents/list-address.ts';
import { DocumentListPage } from '../documents/list-page.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { Loading } from '../parts/loading.tsx';
import { Failure } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { useLanguage } from '../text/language.tsx';
import { addressOfList } from './address.ts';
import {
  displayIn,
  hasOtherFilters,
  isChanged,
  listOf,
  shownAddress,
  type View,
  withDisplay,
  withSavedFilters,
} from './state.ts';
import type { ListPlace } from './use-place.ts';
import { useNoSave, useSaveView, useUnsavedView } from './use-save-view.ts';

const loadNotes = async () => (await import('./view-notes.tsx')).ViewNotes;

/** The document list with the filters, the order and the form of a saved view. */
export function ViewPage() {
  const { text } = useLanguage();
  const id = Number(useParams().id);
  const { data, error, isFetching, refetch } = useQuery(viewsQuery);
  const view = data?.get(id);
  if (view) return <ViewList key={id} view={view} />;
  if (!data && error)
    return (
      <Page title={text('title-saved-view')}>
        <Failure error={error} onRetry={() => refetch()} />
      </Page>
    );
  // A view can be newer than the ones that the page knows.
  return isFetching ? <Loading /> : <Navigate to="/404" replace />;
}

function usePlace(view: View): ListPlace {
  const [search] = useSearchParams();
  const navigate = useNavigate();
  const address = useMemo(() => shownAddress(search, view), [search, view]);
  return {
    address,
    // The saved state has a short address, so it comes back when the user returns to it by hand.
    setAddress: (change, options) => navigate(addressOfList(listOf(change(address), view)), options),
    list: listOf(address, view),
    path: `/view/${view.id}`,
  };
}

function ViewList({ view }: { view: View }) {
  const navigate = useNavigate();
  const place = usePlace(view);
  const { address, setAddress, list, path } = place;
  useUnsavedView(list);
  const { save, isSaving } = useSaveView(view.id);
  const noSave = useNoSave(view, address);
  const display = useMemo(() => displayIn(address), [address]);
  const saveNow = async (): Promise<void> => {
    const isSaved = await save(view, address);
    // The page shows the saved state now, so it gets the short address. The user stays on this page of the list.
    const page = searchText(withPage(new URLSearchParams(), pageFrom(address)));
    if (isSaved) navigate(`${path}${page}`, { replace: true });
  };
  const saveInView =
    noSave === 'view-foreign' ? undefined : { run: saveNow, isDisabled: isSaving || noSave !== undefined };
  return (
    <DisplayContext value={[display, (changes) => setAddress((current) => withDisplay(current, changes))]}>
      <DocumentListPage
        place={place}
        shown={{
          view,
          isChanged: isChanged(address, view),
          resetFilters: hasOtherFilters(address, view)
            ? () => setAddress((current) => withSavedFilters(current, view))
            : undefined,
          save: saveInView,
          notes: (names) => (
            <LaterPart
              load={loadNotes}
              waiting={null}
              place={place}
              names={names}
              view={view}
              save={saveInView}
            />
          ),
        }}
      />
    </DisplayContext>
  );
}

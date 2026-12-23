import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { lazy, Suspense, useEffect, useMemo, useState } from 'react';
import { Link, NavLink, useLocation, useNavigate, useParams } from 'react-router';
import { issueAddress } from '../address.ts';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery } from '../api/queries.ts';
import { notify } from '../notices/store.ts';
import { type SectionName, sections } from '../pages/documents.ts';
import { may } from '../pages/table.ts';
import { Boundary } from '../parts/boundary.tsx';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { CopyId } from '../parts/copy-id.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { useIsLeaving } from '../parts/here.ts';
import { BackIcon, CrossIcon, DownIcon, DownloadIcon, ForwardIcon, TrashIcon } from '../parts/icons.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { Action, MenuOf } from '../parts/menu.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import { useMyself } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { PrintButton } from '../viewer/print.tsx';
import { useListAddress } from './display.ts';
import {
  ContentSection,
  DetailsSection,
  DocumentForm,
  SaveButtons,
  SaveFailure,
  sectionOf,
} from './document-form.tsx';
import styles from './document-page.module.css';
import { wordsToMark } from './filters/choices.ts';
import { filtersFrom } from './list-address.ts';
import { useNames } from './names.ts';
import { type Neighbor, type Neighbors, useNeighbors } from './neighbors.ts';
import { noteOpened } from './place.ts';
import { useDocumentForm } from './use-document-form.ts';

// The fields come first, and they stay when the preview cannot be loaded.
const FilePreview = lazy(() =>
  import('../viewer/file-preview.tsx').then((part) => ({ default: part.FilePreview })),
);

export function DocumentPage() {
  const { text } = useLanguage();
  const id = Number(useParams().id);
  const list = useListAddress();
  const document = useQuery({ ...documentQuery(id), refetchInterval: 30_000 });
  useEffect(() => noteOpened(id), [id]);
  const from = listOf(useLocation().state);
  const neighbors = useNeighbors(id, from);

  // A page that is already there stays when loading it again fails. It can have entries that are not saved.
  if (document.isLoadingError) {
    return (
      <Page title={text('title-documents')}>
        <Failure error={document.error} onRetry={() => document.refetch()} />
        <Link to={list}>{text('back-to-documents')}</Link>
      </Page>
    );
  }
  if (!document.data) return <Loading />;
  const isGone = document.error instanceof RequestError && document.error.kind === 'missing';
  return <DocumentView key={id} document={document.data} isGone={isGone} from={from} neighbors={neighbors} />;
}

/** One document with its fields and its file. Another document gets another view. */
function DocumentView({
  document,
  isGone,
  from,
  neighbors,
}: {
  document: Document;
  isGone: boolean;
  /** The query of the list that the user came from. */
  from: string | undefined;
  neighbors: Neighbors;
}) {
  const { text } = useLanguage();
  const { id } = document;
  const { section } = useParams();
  const navigate = useNavigate();
  const myself = useMyself();
  const isNarrow = useNarrow('laptop');
  const isPhone = useNarrow('phone');
  const state: unknown = useLocation().state;
  const lastList = useListAddress();
  const words = useMemo(() => wordsToMark(filtersFrom(new URLSearchParams(from))), [from]);
  const { names, failed } = useNames([document]);
  const { previous, next, isSearching = false, position, count, list = from } = neighbors;

  const close = () => navigate(list === undefined ? lastList : `/documents${list}`);
  const isLeaving = useIsLeaving(`/documents/${id}`, true);
  const form = useDocumentForm(document, {
    onNoAccess: close,
    // Also when the section seems to be right: the user can have changed it a moment ago.
    onSeek: (field) => navigate(`/documents/${id}/${sectionOf(field)}`, { state, replace: true }),
  });
  const goTo = (other: Neighbor) =>
    navigate(`/documents/${other.id}/${section}`, { state: { list: other.list } });

  // What the server says about this user counts. The right alone is not enough.
  const mayChange = !isGone && may(myself, 'change_document') && document.user_can_change !== false;
  const title = document.title || text('untitled', { id: String(id) });
  const { name, planned }: { name: MessageId; planned?: number } = sections[section as SectionName];
  const isPreview = section === 'preview';
  const buttons = mayChange && (
    <SaveButtons
      form={form}
      hasNext={!!next || isSearching}
      isReady={!isSearching}
      onNext={() => (next ? goTo(next) : close())}
    />
  );
  const tab = (to: SectionName) => (
    <NavLink to={`/documents/${id}/${to}`} state={state} replace>
      {text(sections[to].name)}
    </NavLink>
  );

  return (
    <div className={styles.page}>
      <PageTitle page={title} />
      <div className={styles.top}>
        <header className={styles.heading}>
          <h1>
            <bdi>{title}</bdi>
          </h1>
          <CopyId id={id} />
          <div className={styles.tools}>
            {!isGone && <PrintButton document={document} />}
            <DownloadMenu document={document} />
            {!isGone && (
              <DeleteButton
                document={document}
                title={title}
                onDeleted={() => {
                  if (!form.isHere()) return;
                  form.forget();
                  close();
                }}
              />
            )}
          </div>
        </header>
        <div className={styles.moves}>
          <IconButton label={text('close-document')} icon={<CrossIcon />} onPress={close} />
          <IconButton
            label={text('previous-document')}
            icon={<BackIcon />}
            isDisabled={!previous}
            onPress={() => previous && goTo(previous)}
          />
          {position !== undefined && count !== undefined && (
            <span>{text('document-of', { position, count })}</span>
          )}
          <IconButton
            label={text('next-document')}
            icon={<ForwardIcon />}
            isDisabled={!next}
            onPress={() => next && goTo(next)}
          />
          {!isPhone && buttons}
        </div>
        <div className={styles.messages}>
          {isGone && <Message kind="alarm">{text('document-gone')}</Message>}
          {!isGone && !mayChange && <Message kind="info">{text('read-only')}</Message>}
          {failed.length > 0 && (
            <Failure
              error={failed[0]?.error}
              onRetry={() => failed.forEach((query) => void query.refetch())}
            />
          )}
          {!isPhone && <SaveFailure form={form} section={section} />}
          {planned && (
            <Message
              kind="info"
              actions={
                <a href={issueAddress(planned)} target="_blank" rel="noreferrer">
                  {text('planned-page-task', { number: String(planned) })}
                </a>
              }
            >
              <p>{text('section-planned', { section: text(name as 'section-notes') })}</p>
            </Message>
          )}
        </div>
      </div>
      {/* The form stays in the page while the preview is open, so that no entry is lost. */}
      <div className={styles.side}>
        <nav className={styles.sections} aria-label={text('document-sections')}>
          {tab('details')}
          {tab('content')}
          {isNarrow && tab('preview')}
        </nav>
        {/* Firefox stops with Tab at each area that scrolls. The fields take the keyboard here.
            While another page loads, nobody asks about a new entry any more. So the fields take none. */}
        <div className={styles.form} hidden={isNarrow && isPreview} tabIndex={-1} inert={isLeaving}>
          <DocumentForm form={form}>
            {section === 'content' ? (
              <ContentSection document={document} form={form} names={names} mayChange={mayChange} />
            ) : (
              <DetailsSection document={document} form={form} names={names} mayChange={mayChange} />
            )}
            {isPhone && buttons && (
              <div className={styles.end}>
                <SaveFailure form={form} section={section} />
                {buttons}
              </div>
            )}
          </DocumentForm>
        </div>
      </div>
      {(!isNarrow || isPreview) && (
        <Boundary
          fallback={
            <div className={styles.message}>
              <Message kind="alarm">{text('preview-failed')}</Message>
            </div>
          }
        >
          <Suspense fallback={<Loading />}>
            <FilePreview document={document} words={words} />
          </Suspense>
        </Boundary>
      )}
    </div>
  );
}

/** The query of the list that the user came from. It is missing for an address from somewhere else. */
function listOf(state: unknown): string | undefined {
  const list = state && typeof state === 'object' && 'list' in state ? state.list : undefined;
  return typeof list === 'string' ? list : undefined;
}

function DownloadMenu({ document }: { document: Document }) {
  const { text } = useLanguage();
  const address = `/api/documents/${document.id}/download/`;
  const hasArchive = document.archived_file_name !== null;
  return (
    <MenuOf
      aria-label={text('download')}
      button={
        <ActionButton aria-label={text('download')}>
          <DownloadIcon />
          <span className={styles.word}>{text('download')}</span>
          <DownIcon />
        </ActionButton>
      }
    >
      {hasArchive && (
        <Action href={address} download>
          {text('download-archive')}
        </Action>
      )}
      <Action href={`${address}?original=true`} download>
        {text('download-original')}
      </Action>
      <Action href={`${address}?follow_formatting=true`} download>
        {text('download-named')}
      </Action>
    </MenuOf>
  );
}

/** Only the owner may delete a document. Everybody owns one without an owner. */
function DeleteButton({
  document,
  title,
  onDeleted,
}: {
  document: Document;
  title: string;
  /** The user can have left the page before this comes. */
  onDeleted: () => void;
}) {
  const { text } = useLanguage();
  const { user, ...myself } = useMyself();
  const queries = useQueryClient();
  const [asks, setAsks] = useState(false);
  const deletion = useMutation({
    mutationFn: async () =>
      body(await api.DELETE('/api/documents/{id}/', { params: { path: { id: document.id } } })),
    onSuccess: () => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      notify({ kind: 'good', text: text('document-deleted', { title }) });
      onDeleted();
    },
  });
  const isOwner = user.is_superuser || document.owner === null || document.owner === user.id;
  if (!isOwner || !may({ user, ...myself }, 'delete_document')) return null;
  const close = () => {
    setAsks(false);
    deletion.reset();
  };
  return (
    <>
      <IconButton label={text('delete-document')} icon={<TrashIcon />} onPress={() => setAsks(true)} />
      <Dialog
        isAlert
        title={text('delete-title')}
        isOpen={asks}
        onClose={close}
        actions={
          <>
            <ActionButton main isDisabled={deletion.isPending} onPress={() => deletion.mutate()}>
              {text('delete-confirm')}
            </ActionButton>
            <ActionButton onPress={close}>{text('cancel')}</ActionButton>
          </>
        }
      >
        <p>{text('delete-reason', { title })}</p>
        {deletion.isError && <Failure error={deletion.error} />}
      </Dialog>
    </>
  );
}

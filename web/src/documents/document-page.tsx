import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { lazy, type ReactNode, Suspense, useEffect, useMemo, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  Link,
  Navigate,
  NavLink,
  useLoaderData,
  useLocation,
  useNavigate,
  useNavigationType,
  useParams,
} from 'react-router';
import { issueAddress } from '../address.ts';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery } from '../api/queries.ts';
import { useKeys } from '../keys/use-keys.ts';
import { notify } from '../notices/store.ts';
import { type Gone, type SectionName, sections } from '../pages/documents.ts';
import { Boundary } from '../parts/boundary.tsx';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { CopyId } from '../parts/copy-id.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { useIsLeaving } from '../parts/here.ts';
import {
  BackIcon,
  CrossIcon,
  DownIcon,
  DownloadIcon,
  ForwardIcon,
  PeopleIcon,
  TrashIcon,
} from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { Action, MenuOf } from '../parts/menu.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { PrintButton } from '../viewer/print.tsx';
import type { AccessDialogProps } from './access-dialog.tsx';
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
import { type Neighbor, useNeighbors } from './neighbors.ts';
import { noteOpened } from './place.ts';
import { useCustomFields } from './use-custom-fields.ts';
import { useDocumentForm } from './use-document-form.ts';

// The fields come first, and they stay when the preview cannot be loaded.
const FilePreview = lazy(() =>
  import('../viewer/file-preview.tsx').then((part) => ({ default: part.FilePreview })),
);

/** How the user goes from one document to another. A save at the end of the list leads back to the list. */
const steps = ['next', 'previous', 'save'] as const;
type Step = (typeof steps)[number];

/** What the address keeps about the way to a document. */
interface Way {
  /** The query of the list that the user came from. It is missing for an address from somewhere else. */
  list?: string | undefined;
  step?: Step | undefined;
  /** The document before this step. */
  before?: number | undefined;
}

/** The parts of the page above the fields. They stay when another document opens, and the view fills them. */
interface Places {
  tools: HTMLElement | null;
  buttons: HTMLElement | null;
  messages: HTMLElement | null;
}

/**
 * The page has the buttons for the next and the previous document itself. They must stay when another document
 * opens: a click does not count when its button goes away in the middle of it.
 */
export function DocumentPage() {
  const { text } = useLanguage();
  const id = Number(useParams().id);
  const { section } = useParams();
  const navigate = useNavigate();
  const lastList = useListAddress();
  const loaded = useLoaderData() as Gone | null;
  const { data, error, isLoadingError, refetch } = useQuery({
    ...documentQuery(id),
    refetchInterval: 30_000,
    enabled: !loaded?.isGone,
  });
  const isMissing = error instanceof RequestError && error.kind === 'missing';
  // Two steps right after each other can cancel the question of the first one. Then only the page itself asks.
  const isGone = loaded?.isGone || (isLoadingError && isMissing);
  useEffect(() => {
    if (!isGone) noteOpened(id);
  }, [id, isGone]);
  const { list: from, step, before } = wayOf(useLocation().state);
  const neighbors = useNeighbors(
    id,
    from,
    before === undefined ? undefined : { id: before, isBefore: step !== 'previous' },
  );
  const { previous, next, isLoading = false, position, count, list = from } = neighbors;
  const isSearching = !next && isLoading;
  const [tools, setTools] = useState<HTMLElement | null>(null);
  const [buttons, setButtons] = useState<HTMLElement | null>(null);
  const [messages, setMessages] = useState<HTMLElement | null>(null);
  // Somebody who comes back with the browser stays here. Another step would make this a trap.
  const isOnTheWay = useNavigationType() !== 'POP' && step !== undefined;
  const target = step === 'previous' ? previous : next;
  // The user reads now that nothing comes next. A new document in the list must not take the page away.
  const [end, setEnd] = useState<number>();
  if (isGone && isOnTheWay && !isLoading && !target && end !== id) setEnd(id);

  const listAddress = list === undefined ? lastList : `/documents${list}`;
  const close = () => navigate(listAddress);
  const addressOf = (other: Neighbor) => `/documents/${other.id}/${section}`;
  const wayTo = (other: Neighbor, way: Step): Way => ({ list: other.list, step: way, before: id });
  const goTo = (other: Neighbor, way: Step) => navigate(addressOf(other), { state: wayTo(other, way) });

  useKeys(text('keys-document'), [
    { key: 'Mod+Forward', meaning: text('next-document'), run: () => next && goTo(next, 'next') },
    {
      key: 'Mod+Back',
      meaning: text('previous-document'),
      run: () => previous && goTo(previous, 'previous'),
    },
    { key: 'Escape', meaning: text('close-document'), run: close },
  ]);

  // A page that is already there stays when loading it again fails. It can have entries that are not saved.
  if (isLoadingError && !isGone) {
    return (
      <Page title={text('title-documents')}>
        <Failure error={error} onRetry={() => refetch()} />
        <Link to={lastList}>{text('back-to-documents')}</Link>
      </Page>
    );
  }
  if (isGone && from === undefined) return <Navigate to="/404" replace />;
  if (!isGone && !data) return <Loading />;

  const title = isGone ? text('title-documents') : data?.title || text('untitled', { id: String(id) });
  const missing = () => {
    if (isOnTheWay && end === id && step === 'save') return <Navigate to={listAddress} replace />;
    if (!isOnTheWay || end === id) return <Missing list={listAddress} />;
    return target ? <Navigate to={addressOf(target)} state={wayTo(target, step)} replace /> : <Loading />;
  };
  return (
    <div className={styles.page}>
      <PageTitle page={title} />
      <div className={styles.top}>
        <header className={styles.heading}>
          {/* The focus stays on "next", so a screen reader would not say which document is open now. */}
          <h1 aria-live="polite">
            <bdi>{title}</bdi>
          </h1>
          {!isGone && <CopyId key={id} id={id} />}
          <div className={styles.tools} ref={setTools} />
        </header>
        <div className={styles.moves}>
          <IconButton label={text('close-document')} icon={<CrossIcon />} onPress={close} />
          <IconButton
            label={text('previous-document')}
            icon={<BackIcon />}
            isDisabled={!previous}
            onPress={() => previous && goTo(previous, 'previous')}
          />
          {position !== undefined && count !== undefined && (
            <span>{text('document-of', { position, count })}</span>
          )}
          <IconButton
            label={text('next-document')}
            icon={<ForwardIcon />}
            isDisabled={!next}
            onPress={() => next && goTo(next, 'next')}
          />
          <div ref={setButtons} />
        </div>
        <div className={styles.messages} ref={setMessages}>
          {isGone && missing()}
        </div>
      </div>
      {data && !isGone && (
        <DocumentView
          key={id}
          document={data}
          title={title}
          isGone={isMissing}
          from={from}
          places={{ tools, buttons, messages }}
          hasNext={!!next || isSearching}
          isSearching={isSearching}
          onNext={() => (next ? goTo(next, 'save') : close())}
          onClose={close}
        />
      )}
    </div>
  );
}

/** One document with its fields and its file. Another document gets another view. */
function DocumentView({
  document,
  title,
  isGone,
  from,
  places,
  hasNext,
  isSearching,
  onNext,
  onClose,
}: {
  document: Document;
  title: string;
  /** Somebody has deleted it while it was open. */
  isGone: boolean;
  /** The query of the list that the user came from. */
  from: string | undefined;
  places: Places;
  hasNext: boolean;
  /** Whether it is still unknown what comes next. */
  isSearching: boolean;
  onNext: () => void;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const { id } = document;
  const { section } = useParams();
  const navigate = useNavigate();
  const isNarrow = useNarrow('laptop');
  const isPhone = useNarrow('phone');
  const state: unknown = useLocation().state;
  const words = useMemo(() => wordsToMark(filtersFrom(new URLSearchParams(from))), [from]);
  const { names, failed: failedNames } = useNames([document]);
  const { fields, failed: failedFields } = useCustomFields(true, [document]);
  const failed = [...failedNames, ...failedFields];
  const isLeaving = useIsLeaving(`/documents/${id}`, true);
  const form = useDocumentForm(document, {
    onNoAccess: onClose,
    knowsTag: (tag) => !names.tag || names.tag.has(tag),
    // Also when the section seems to be right: the user can have changed it a moment ago.
    onSeek: (field) => navigate(`/documents/${id}/${sectionOf(field)}`, { state, replace: true }),
  });

  // The server knows the rules. It says for each document what this user may do with it.
  const access = isGone ? undefined : document.user_access;
  const mayChange = access?.change === true;
  const { name, planned }: { name: MessageId; planned?: number } = sections[section as SectionName];
  const isPreview = section === 'preview';
  useKeys(text('keys-document'), [
    mayChange && { key: 'Mod+s', meaning: text('save'), run: () => form.save() },
    mayChange && {
      key: 'Mod+Shift+s',
      meaning: text(hasNext ? 'save-next' : 'save-close'),
      run: () => !isSearching && form.save(onNext),
    },
  ]);
  const buttons = mayChange && (
    <SaveButtons form={form} hasNext={hasNext} isReady={!isSearching} onNext={onNext} />
  );
  const tab = (to: SectionName) => (
    <NavLink to={`/documents/${id}/${to}`} state={state} replace>
      {text(sections[to].name)}
    </NavLink>
  );

  return (
    <>
      <In place={places.tools}>
        {!isGone && <PrintButton document={document} />}
        <DownloadMenu document={document} />
        <AccessButton
          document={document}
          title={title}
          isAllowed={access?.share === true}
          onNoAccess={() => {
            if (!form.isHere()) return;
            form.forget();
            onClose();
          }}
        />
        {!isGone && (
          <DeleteButton
            document={document}
            title={title}
            isAllowed={access?.delete === true}
            onDeleted={() => {
              if (!form.isHere()) return;
              form.forget();
              onClose();
            }}
          />
        )}
      </In>
      <In place={places.buttons}>{!isPhone && buttons}</In>
      <In place={places.messages}>
        {isGone && <Message kind="alarm">{text('document-gone')}</Message>}
        {!isGone && !mayChange && <Message kind="info">{text('read-only')}</Message>}
        {failed.length > 0 && (
          <Failure error={failed[0]?.error} onRetry={() => failed.forEach((query) => void query.refetch())} />
        )}
        {!isPhone && <SaveFailure form={form} fields={fields} section={section} />}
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
      </In>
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
              <DetailsSection
                document={document}
                form={form}
                names={names}
                fields={fields}
                mayChange={mayChange}
              />
            )}
            {isPhone && buttons && (
              <div className={styles.end}>
                <SaveFailure form={form} fields={fields} section={section} />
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
    </>
  );
}

/** Takes the place of a document that was deleted or hidden since the list was loaded. */
function Missing({ list }: { list: string }) {
  const { text } = useLanguage();
  return (
    <Message kind="alarm" actions={<Link to={list}>{text('back-to-documents')}</Link>}>
      {text('document-missing')}
    </Message>
  );
}

/** Shows something in a part of the page that is there before this one and after it. */
const In = ({ place, children }: { place: HTMLElement | null; children: ReactNode }) =>
  place && createPortal(children, place);

function wayOf(state: unknown): Way {
  const { list, step, before }: Partial<Record<keyof Way, unknown>> =
    state && typeof state === 'object' ? state : {};
  return {
    list: typeof list === 'string' ? list : undefined,
    step: steps.find((known) => known === step),
    before: typeof before === 'number' ? before : undefined,
  };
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

const loadAccess = async () => (await import('./access-dialog.tsx')).AccessDialog;

/** Opens the dialog with the owner and the shared access. */
function AccessButton({
  isAllowed,
  ...props
}: Omit<AccessDialogProps, 'isOpen' | 'onClose'> & { isAllowed: boolean }) {
  const { text } = useLanguage();
  const [isOpen, setOpen] = useState(false);
  // An open dialog stays when the right goes away, so that the user can read what the server says.
  if (!isAllowed && !isOpen) return null;
  return (
    <>
      <IconButton label={text('access')} icon={<PeopleIcon />} onPress={() => setOpen(true)} />
      <LaterDialog<AccessDialogProps>
        {...props}
        load={loadAccess}
        isOpen={isOpen}
        onClose={() => setOpen(false)}
      />
    </>
  );
}

/** Moves the document to the trash, after a question. */
function DeleteButton({
  document,
  title,
  isAllowed,
  onDeleted,
}: {
  document: Document;
  title: string;
  /** What the server says about this user and this document. */
  isAllowed: boolean;
  /** The user can have left the page before this comes. */
  onDeleted: () => void;
}) {
  const { text } = useLanguage();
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
  // An open question stays when the right goes away, so that the user can read what the server says.
  if (!isAllowed && !asks) return null;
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

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  type ReactNode,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react';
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
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery } from '../api/queries.ts';
import { useKeys } from '../keys/use-keys.ts';
import { notify } from '../notices/store.ts';
import { type Gone, type SectionName, sections } from '../pages/documents.ts';
import { isOpen, may, pages } from '../pages/table.ts';
import { AtEnd } from '../parts/at-end.tsx';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { CopyId } from '../parts/copy-id.tsx';
import { focusContent } from '../parts/focus.ts';
import { useIsLeaving } from '../parts/here.ts';
import {
  BackIcon,
  CrossIcon,
  DownIcon,
  DownloadIcon,
  ForwardIcon,
  LinkIcon,
  MoreIcon,
  PeopleIcon,
  TrashIcon,
} from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { Action, MenuOf } from '../parts/menu.tsx';
import { Failure, Message } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { PageTitle } from '../parts/page-title.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { Tabs } from '../parts/tabs.tsx';
import type { ShareDialogProps } from '../shares/share-dialog.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { restore } from '../trash/undo.ts';
import { fileOf } from '../viewer/file.ts';
import { PrintButton } from '../viewer/print.tsx';
import { addressOfList } from '../views/address.ts';
import { useUnsavedView } from '../views/use-save-view.ts';
import type { AccessDialogProps } from './access-dialog.tsx';
import { useFormChoices, useManualWorkflows } from './bulk/manual.ts';
import type { ReadOneProps } from './bulk/read-one.tsx';
import { useListAddress } from './display.ts';
import { ContentSection, DetailsSection, DocumentForm, SaveButtons, SaveMessages } from './document-form.tsx';
import styles from './document-page.module.css';
import { wordsToMark } from './filters/choices.ts';
import { filtersFrom } from './list-address.ts';
import { canMail } from './mail.ts';
import type { MailDialogProps } from './mail-dialog.tsx';
import { useNames } from './names.ts';
import { type Neighbor, useNeighbors } from './neighbors.ts';
import { TagsUnknown } from './newest-tags.ts';
import { askToClose, subscribeToOpen } from './open/kept.ts';
import { closeDocuments, needsRoom, noteOpen, openDocument } from './open/list.ts';
import { noteOpened } from './place.ts';
import { sectionOf } from './save-document.ts';
import type { DuplicatesSectionProps } from './sections/duplicates.tsx';
import type { FileDataSectionProps } from './sections/file-data.tsx';
import type { HistorySectionProps } from './sections/history.tsx';
import type { NotesSectionProps } from './sections/notes.tsx';
import { useCustomFields } from './use-custom-fields.ts';
import { useDocumentForm } from './use-document-form.ts';
import { useNotes } from './use-notes.ts';
import { useSuggestions } from './use-suggestions.ts';

// The fields come first, and they stay when the preview cannot be loaded.
const loadPreview = async () => (await import('../viewer/file-preview.tsx')).FilePreview;
const loadNotes = async () => (await import('./sections/notes.tsx')).NotesSection;
const loadHistory = async () => (await import('./sections/history.tsx')).HistorySection;
const loadFileData = async () => (await import('./sections/file-data.tsx')).FileDataSection;
const loadDuplicates = async () => (await import('./sections/duplicates.tsx')).DuplicatesSection;

const trashPage = pages.find(({ path }) => path === 'trash');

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
  const { data, dataUpdatedAt, error, isLoadingError, refetch } = useQuery({
    ...documentQuery(id),
    refetchInterval: 30_000,
    enabled: !loaded?.isGone,
  });
  // An outage says nothing about access. After a 404, wait for a successful lookup.
  const wasMissing = useSyncExternalStore(subscribeToOpen, () => openDocument(id)?.isMissing);
  const isMissing = !!error && (wasMissing || (error instanceof RequestError && error.kind === 'missing'));
  // Two steps right after each other can cancel the question of the first one. Then only the page itself asks.
  const isGone = loaded?.isGone || (isLoadingError && isMissing);
  useEffect(() => {
    if (!isGone) noteOpened(id);
  }, [id, isGone]);
  const { list: from = openDocument(id)?.list, step, before } = wayOf(useLocation().state);
  const openTitle = isGone ? undefined : data?.title;
  const waitsFor = useSyncExternalStore(subscribeToOpen, () => needsRoom(id));
  useEffect(() => {
    if (openTitle === undefined) return;
    if (waitsFor) {
      const stay = () => navigate(`/documents/${waitsFor}/details`, { replace: true });
      askToClose({ ids: [waitsFor], stay });
    } else noteOpen({ id, title: openTitle, list: from, isMissing });
  }, [id, openTitle, from, waitsFor, navigate, isMissing]);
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
  // Navigate starts over if its state changes while the next document loads.
  const targetList = target?.list;
  const onward = useMemo<Way>(() => ({ list: targetList, step, before: id }), [targetList, step, id]);
  // The user reads now that nothing comes next. A new document in the list must not take the page away.
  const [end, setEnd] = useState<number>();
  if (isGone && isOnTheWay && !isLoading && !target && end !== id) setEnd(id);

  const listAddress = list === undefined ? lastList : addressOfList(list);
  useUnsavedView(list);
  const isListed = useSyncExternalStore(subscribeToOpen, () => !!openDocument(id));
  const wasListed = useRef<number>(undefined);
  const leave = useEffectEvent(() => navigate(listAddress));
  // Also the list at the side can close this document, and somebody else can delete it.
  useEffect(() => {
    if (isListed) wasListed.current = id;
    else if (wasListed.current === id) {
      wasListed.current = undefined;
      leave();
    }
  }, [isListed, id]);
  /** Without a question. The user has saved everything or said yes before. */
  const closeNow = () => (isListed ? closeDocuments([id]) : navigate(listAddress));
  const close = () => (openDocument(id)?.entries ? askToClose({ ids: [id] }) : closeNow());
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
    { key: 'Escape', meaning: text('close-document'), run: () => close() },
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
  // Even without a server copy, the user can still copy what they wrote in this tab.
  const entries = openDocument(id)?.entries;
  if (isGone && entries) {
    const texts = [...entries.edits, ...entries.typed].map(([, value]) => {
      if (value && typeof value === 'object' && 'text' in value && typeof value.text === 'string')
        return value.text;
      return typeof value === 'string' ? value : JSON.stringify(value);
    });
    if (entries.note) texts.push(entries.note);
    return (
      <Page title={text('title-documents')}>
        <Missing list={listAddress} />
        <h2>{text('document-recover')}</h2>
        {texts.map(
          (value, index) =>
            value && (
              <p key={String(index)} className={styles.recover}>
                <bdi>{value}</bdi>
              </p>
            ),
        )}
      </Page>
    );
  }
  if (isGone && from === undefined) return <Navigate to="/404" replace />;
  if (!isGone && (!data || waitsFor)) return <Loading />;

  const title = isGone ? text('title-documents') : data?.title || text('untitled', { id: String(id) });
  const missing = () => {
    if (isOnTheWay && end === id && step === 'save') return <Navigate to={listAddress} replace />;
    if (!isOnTheWay || end === id) return <Missing list={listAddress} />;
    return target ? <Navigate to={addressOf(target)} state={onward} replace /> : <Loading />;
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
          {!isGone && !isMissing && <CopyId key={id} id={id} />}
          <div className={styles.tools} ref={setTools} />
        </header>
        <div className={styles.moves}>
          <IconButton label={text('close-document')} icon={<CrossIcon />} onPress={() => close()} />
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
          loadedAt={dataUpdatedAt}
          title={title}
          isGone={isMissing}
          from={from}
          places={{ tools, buttons, messages }}
          hasNext={!!next || isSearching}
          isSearching={isSearching}
          onNext={() => (next ? goTo(next, 'save') : openDocument(id)?.entries?.note ? close() : closeNow())}
          onClose={closeNow}
        />
      )}
    </div>
  );
}

/** One document with its fields and its file. Another document gets another view. */
function DocumentView({
  document,
  loadedAt,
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
  /** The time of the last answer, also of one without a change. */
  loadedAt: number;
  title: string;
  /** The document is gone or no longer visible to this user. */
  isGone: boolean;
  /** The query of the list that the user came from. */
  from: string | undefined;
  places: Places;
  hasNext: boolean;
  /** Whether it is still unknown what comes next. */
  isSearching: boolean;
  onNext: () => void;
  onClose: (replace?: boolean) => void;
}) {
  const { text } = useLanguage();
  const { id } = document;
  const { time } = useFormats();
  const { section: requested } = useParams() as { section: SectionName };
  const myself = useMyself();
  const navigate = useNavigate();
  const isNarrow = useNarrow('laptop');
  const isPhone = useNarrow('phone');
  const isLow = useNarrow('low');
  const state: unknown = useLocation().state;
  const words = useMemo(() => wordsToMark(filtersFrom(new URLSearchParams(from))), [from]);
  // Somebody else can give the document a tag that is newer than the names on this page. A document without a
  // change is the same object after each load, so a private name is not asked for again and again.
  const [latest, setLatest] = useState({ document, loadedAt });
  if (latest.document !== document) setLatest({ document, loadedAt });
  const { names, failed: failedNames } = useNames([document], latest.loadedAt);
  const { fields, seen, failed: failedFields } = useCustomFields(true, [document], latest.loadedAt);
  const failed = [...failedNames, ...failedFields];
  const isLeaving = useIsLeaving(`/documents/${id}`, true);
  // The server knows the rules. It says for each document what this user may do with it.
  const access = isGone ? undefined : document.user_access;
  const mayChange = access?.change === true;
  const form = useDocumentForm(document, {
    mayChange,
    onNoAccess: onClose,
    tags: names.tag,
    fields,
    // Also when the section seems to be right: the user can have changed it a moment ago.
    onSeek: (field) => navigate(`/documents/${id}/${sectionOf(field)}`, { state, replace: true }),
  });

  const suggestions = useSuggestions(document, names.tag, mayChange);
  const notes = useNotes(document, mayChange);
  const duplicates = document.duplicate_documents;
  /** The sections of this document that this user can see. */
  const hasSection: Record<SectionName, boolean> = {
    details: true,
    content: true,
    preview: true,
    notes: notes.isShown && (!isGone || notes.hasDraft),
    // Whoever may share the document may also read what was in it before.
    history:
      may(myself, 'view_logentry') && myself.settings.auditlog_enabled === true && access?.share === true,
    metadata: !isGone,
    duplicates: !isGone && duplicates.length > 0,
    permissions: access?.share === true,
  };
  const section = hasSection[requested] ? requested : 'details';
  const isPreview = section === 'preview';
  const saveMessages = <SaveMessages form={form} fields={seen} section={section} tags={names.tag} />;
  /** The sections beside the form load when they open. The form keeps its entries meanwhile. */
  const isForm = ['details', 'content', 'preview', 'permissions'].includes(section);
  /** The buttons are below the page, where they stay in sight while the whole page scrolls. */
  const isAtEnd = isLow && isForm && !(isNarrow && isPreview);
  useKeys(text('keys-document'), [
    mayChange && { key: 'Mod+s', meaning: text('save'), run: () => form.save() },
    mayChange && {
      key: 'Mod+Shift+s',
      meaning: text(hasNext ? 'save-next' : 'save-close'),
      run: () => !isSearching && form.save(onNext),
    },
  ]);
  /** The user has given the document away or deleted it, and has read before that the entries go too. */
  const leave = () => {
    if (form.isHere()) onClose();
  };
  const buttons = mayChange && (
    <SaveButtons form={form} hasNext={hasNext} isReady={!isSearching} onNext={onNext} />
  );
  const tab = (to: SectionName, label = text(sections[to] as 'section-details')) =>
    hasSection[to] && (
      <NavLink to={`/documents/${id}/${to}`} state={state} replace>
        {label}
      </NavLink>
    );
  return (
    <>
      {/* Keep the preview mounted when switching away from a section that became unavailable. */}
      {section !== requested && <Navigate to={`/documents/${id}/details`} state={state} replace />}
      <In place={places.tools}>
        {!isGone && (
          <>
            <PrintButton document={document} />
            <DownloadMenu document={document} />
            <AccessButton
              document={document}
              title={title}
              isAllowed={access?.share === true}
              entries={form}
              onNoAccess={leave}
              isAsked={section === 'permissions'}
              onAnswered={() => navigate(`/documents/${id}/details`, { state, replace: true })}
            />
            {may(myself, 'view_sharelink') && <ShareButton document={document} title={title} />}
            <MoreMenu
              document={document}
              mayChange={mayChange}
              hasDraft={form.isChanged || notes.hasDraft}
              isSaving={form.isSaving}
            />
            <DeleteButton
              document={document}
              title={title}
              isAllowed={access?.delete === true}
              hasEntries={form.isChanged || notes.hasDraft}
              onDeleted={leave}
            />
          </>
        )}
      </In>
      <In place={places.buttons}>{!isPhone && !isAtEnd && buttons}</In>
      <In place={places.messages}>
        {isGone && <Message kind="alarm">{text('document-gone')}</Message>}
        {!isGone && form.newer && (
          <Message
            kind="info"
            actions={
              <ActionButton isDisabled={form.isSaving} onPress={form.discard}>
                {text('document-load-newer')}
              </ActionButton>
            }
          >
            {text('document-newer', { time: time(form.newer) })}
          </Message>
        )}
        {!isGone && !mayChange && <Message kind="info">{text('read-only')}</Message>}
        {/* A save that stops because of the names says it itself, and its button loads them too. */}
        {failed.length > 0 && !(form.error instanceof TagsUnknown) && (
          <Failure error={failed[0]?.error} onRetry={() => failed.forEach((query) => void query.refetch())} />
        )}
        {!isGone && !(isAtEnd && buttons) && saveMessages}
      </In>
      {/* The form stays in the page while the preview is open, so that no entry is lost. */}
      <div className={styles.side}>
        <Tabs label={text('document-sections')}>
          {tab('details')}
          {tab('content')}
          {isNarrow && tab('preview')}
          {tab('notes', text('notes-tab', { count: notes.notes.length }))}
          {tab('history')}
          {tab('metadata')}
          {tab('duplicates')}
        </Tabs>
        {/* Firefox stops with Tab at each area that scrolls. The fields take the keyboard here.
            While another page loads, nobody asks about a new entry any more. So the fields take none. */}
        <div className={styles.form} hidden={isNarrow && isPreview} tabIndex={-1} inert={isLeaving}>
          {section === 'notes' && <LaterPart<NotesSectionProps> load={loadNotes} id={id} notes={notes} />}
          {section === 'history' && (
            <LaterPart<HistorySectionProps> load={loadHistory} document={document} names={names} />
          )}
          {section === 'metadata' && (
            <LaterPart<FileDataSectionProps> load={loadFileData} document={document} />
          )}
          {section === 'duplicates' && (
            <LaterPart<DuplicatesSectionProps>
              load={loadDuplicates}
              duplicates={duplicates}
              seesTrash={!!trashPage && isOpen(trashPage, myself)}
            />
          )}
          <DocumentForm form={form}>
            {isForm && section === 'content' && (
              <ContentSection document={document} form={form} names={names} mayChange={mayChange} />
            )}
            {isForm && section !== 'content' && (
              <DetailsSection
                document={document}
                form={form}
                names={names}
                fields={fields}
                seenFields={seen}
                mayChange={mayChange}
                suggestions={suggestions}
              />
            )}
          </DocumentForm>
        </div>
      </div>
      {isAtEnd && buttons && (
        <AtEnd messages={saveMessages} isInert={isLeaving}>
          {buttons}
        </AtEnd>
      )}
      {(!isNarrow || isPreview) && (
        <LaterPart
          load={loadPreview}
          document={document}
          words={words}
          isPaused={isGone}
          failedClass={styles.message}
        />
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
  return (
    <MenuOf
      aria-label={text('download')}
      button={
        <ActionButton aria-label={text('download')}>
          <DownloadIcon />
          <span className={styles.word}>{text('download')}</span>
          <span className={styles.arrow}>
            <DownIcon />
          </span>
        </ActionButton>
      }
    >
      {fileOf(document).hasArchive && (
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

const loadMail = async () => (await import('./mail-dialog.tsx')).MailDialog;
const loadRunOne = async () => (await import('./bulk/run-workflow.tsx')).RunOne;
const loadForm = async () => (await import('./bulk/run-zones.tsx')).ReadForm;
const loadReadOne = async () => (await import('./bulk/read-one.tsx')).ReadOne;

/** What nobody needs often. */
function MoreMenu({
  document,
  mayChange,
  hasDraft,
  isSaving,
}: {
  document: Document;
  mayChange: boolean;
  hasDraft: boolean;
  isSaving: boolean;
}) {
  const { text } = useLanguage();
  const mayMail = canMail(useMyself());
  const actions = useRef<HTMLButtonElement>(null);
  const workflows = useManualWorkflows();
  const forms = useFormChoices();
  const [asks, setAsks] = useState<'mail' | 'read' | 'workflow' | 'zones'>();
  const close = () => setAsks(undefined);
  // An open dialog stays when a right goes away, so that the user can read what the server says.
  if (!mayChange && !mayMail && !asks) return null;
  return (
    <>
      <MenuOf
        aria-label={text('bulk-more')}
        button={<IconButton ref={actions} label={text('bulk-more')} icon={<MoreIcon />} />}
        onAction={(id) => setAsks(id === 'workflow' || id === 'mail' || id === 'zones' ? id : 'read')}
      >
        {mayMail && <Action id="mail">{text('send-by-mail')}</Action>}
        {mayChange && <Action id="read">{text('read-again')}</Action>}
        {mayChange && forms.length > 0 && (
          <Action id="zones" isDisabled={isSaving}>
            {text('zones-run')}
          </Action>
        )}
        {mayChange && workflows.length > 0 && (
          <Action id="workflow" isDisabled={!document.user_access?.share}>
            {text('run-workflow')}
          </Action>
        )}
      </MenuOf>
      {asks === 'zones' && (
        <LaterDialog
          load={loadForm}
          document={document}
          choices={mayChange ? forms : []}
          hasDraft={hasDraft}
          isOpen
          onClose={close}
        />
      )}
      {asks === 'workflow' && (
        <LaterDialog load={loadRunOne} document={document} choices={workflows} isOpen onClose={close} />
      )}
      <LaterDialog<ReadOneProps>
        load={loadReadOne}
        document={document}
        isOpen={asks === 'read'}
        onClose={close}
      />
      <LaterDialog<MailDialogProps>
        load={loadMail}
        ids={[document.id]}
        count={1}
        isOpen={asks === 'mail'}
        onClose={close}
        onFocusLost={() => {
          // The dialog can open before the menu has returned focus to its button.
          if (actions.current) actions.current.focus();
          else focusContent();
        }}
      />
    </>
  );
}

const loadShares = async () => (await import('../shares/share-dialog.tsx')).ShareDialog;

/** Opens the dialog with the links for people without an account. */
function ShareButton(props: Pick<ShareDialogProps, 'document' | 'title'>) {
  const { text } = useLanguage();
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <IconButton label={text('share-title')} icon={<LinkIcon />} onPress={() => setOpen(true)} />
      <LaterDialog<ShareDialogProps>
        {...props}
        load={loadShares}
        isOpen={isOpen}
        onClose={() => setOpen(false)}
      />
    </>
  );
}

const loadAccess = async () => (await import('./access-dialog.tsx')).AccessDialog;

/** Opens the dialog with the owner and the shared access. */
function AccessButton({
  isAllowed,
  isAsked,
  onAnswered,
  ...props
}: Omit<AccessDialogProps, 'isOpen' | 'onClose'> & {
  isAllowed: boolean;
  /** The address of the page is the one of the dialog. */
  isAsked: boolean;
  /** The dialog has closed, so the page needs another address. */
  onAnswered: () => void;
}) {
  const { text } = useLanguage();
  const [isPressed, setPressed] = useState(false);
  const isOpen = isPressed || isAsked;
  // An open dialog stays when the right goes away, so that the user can read what the server says.
  if (!isAllowed && !isOpen) return null;
  return (
    <>
      <IconButton label={text('access')} icon={<PeopleIcon />} onPress={() => setPressed(true)} />
      <LaterDialog<AccessDialogProps>
        {...props}
        load={loadAccess}
        isOpen={isOpen}
        onClose={() => {
          setPressed(false);
          if (isAsked) onAnswered();
        }}
      />
    </>
  );
}

/** Moves the document to the trash, after a question. */
function DeleteButton({
  document,
  title,
  isAllowed,
  hasEntries,
  onDeleted,
}: {
  document: Document;
  title: string;
  /** What the server says about this user and this document. */
  isAllowed: boolean;
  /** The page has entries that are not saved. They get lost with the document. */
  hasEntries: boolean;
  /** The user can have left the page before this comes. */
  onDeleted: () => void;
}) {
  const { text } = useLanguage();
  const app = useApp();
  const queries = useQueryClient();
  const [asks, setAsks] = useState(false);
  const deletion = useMutation({
    mutationKey: ['delete-document', document.id],
    mutationFn: async () =>
      body(await api.DELETE('/api/documents/{id}/', { params: { path: { id: document.id } } })),
    onSuccess: () => {
      queries.invalidateQueries({ queryKey: ['documents'] });
      notify(
        {
          kind: 'good',
          text: text('document-deleted', { title }),
          link: { to: '/trash', text: text('open-trash') },
          undo: { text: text('undo'), run: () => void restore(app, { ids: [document.id], title }) },
        },
        { isKept: true },
      );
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
      <RemovalQuestion
        title={text('delete-title')}
        confirm={text('delete-confirm')}
        isOpen={asks}
        isBusy={deletion.isPending}
        error={deletion.error}
        onConfirm={() => deletion.mutate()}
        onClose={close}
      >
        <p>{text('delete-reason', { title })}</p>
        {hasEntries && <p>{text('delete-entries')}</p>}
      </RemovalQuestion>
    </>
  );
}

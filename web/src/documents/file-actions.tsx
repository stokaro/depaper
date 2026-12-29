import { useMutation, useQueryClient } from '@tanstack/react-query';
import { type ReactNode, useId, useState, useSyncExternalStore } from 'react';
import { Toolbar } from 'react-aria-components';
import { api, body, type Document, RequestError } from '../api/client.ts';
import { documentQuery, trash } from '../api/start-queries.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import {
  DocumentsIcon,
  DownIcon,
  DownloadIcon,
  EditIcon,
  LinkIcon,
  LockIcon,
  TrashIcon,
} from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { Action, ActionLine, MenuOf, MenuPart } from '../parts/menu.tsx';
import { Failure } from '../parts/message.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { UploadIcon } from '../parts/start-icons.tsx';
import type { ShareDialogProps } from '../shares/share-dialog.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { restore } from '../trash/undo.ts';
import { progressOf, stepTexts, workText } from '../uploads/status.ts';
import { isFinished, type Upload } from '../uploads/store.ts';
import { outcomeText } from '../uploads/text.ts';
import { fileOf, numberOf, type ShownFile } from '../viewer/file.ts';
import { useKeptPassword } from '../viewer/passwords.ts';
import { PrintButton } from '../viewer/print.tsx';
import styles from './document-page.module.css';
import { chooseVersion, openDocument } from './open/list.ts';
import { shownVersion } from './shown-version.ts';
import { UploadVersion } from './upload-version.tsx';
import type { DocumentFormState } from './use-document-form.ts';

const loadMore = async () => (await import('./more-menu.tsx')).MoreMenu;
const loadEditor = async () => (await import('./edit-pdf/editor.tsx')).Editor;
const loadVersions = async () => (await import('./bulk/versions-dialog.tsx')).VersionsDialog;

/** File controls and actions that always apply to the whole document. */
export function FileActions({
  document,
  title,
  form,
  hasDraft,
  isEarlier,
  onDeleted,
  children,
}: {
  document: Document;
  title: string;
  form: DocumentFormState;
  hasDraft: boolean;
  isEarlier: boolean;
  onDeleted: () => void;
  children: ReactNode;
}) {
  const myself = useMyself();
  const access = document.user_access;
  const { text } = useLanguage();
  return (
    <Toolbar aria-label={text('document-actions')} className={styles.tools ?? ''}>
      <PrintButton document={document} />
      <DownloadMenu document={document} />
      <PdfButton document={document} busy={hasDraft || form.isSaving} />
      <VersionMenu
        document={document}
        isSaving={form.isSaving}
        hasTextChanges={form.hasTextChanges}
        discardText={form.discardText}
      />
      {children}
      {may(myself, 'view_sharelink') && <ShareButton document={document} title={title} />}
      {!isEarlier && (
        <LaterPart
          load={loadMore}
          waiting={null}
          document={document}
          mayChange={access?.change === true}
          hasDraft={hasDraft}
          isSaving={form.isSaving}
        />
      )}
      <DeleteButton
        document={document}
        title={title}
        isAllowed={!isEarlier && access?.delete === true}
        hasEntries={hasDraft}
        onDeleted={onDeleted}
      />
    </Toolbar>
  );
}

function PdfButton({ document, busy }: { document: Document; busy: boolean }) {
  const { text } = useLanguage();
  const file = numberOf(fileOf(document));
  const unlock = !!useKeptPassword(file);
  const [opened, setOpened] = useState<{ file: number; newest: number; unlock: boolean }>();
  const newest = document.versions[0]?.id ?? document.id;
  const allowed =
    document.user_access?.change && document.user_access.share && fileOf(document).type === 'application/pdf';
  return (
    <>
      {allowed && (
        <IconButton
          icon={unlock ? <LockIcon /> : <EditIcon />}
          reason={busy ? text('pdf-unsaved') : undefined}
          label={text(unlock ? 'pdf-unlock' : 'pdf-edit')}
          onPress={() => setOpened({ file, newest, unlock })}
        />
      )}
      {opened && (
        <LaterDialog
          load={loadEditor}
          isOpen
          onClose={() => setOpened(undefined)}
          source={opened}
          document={document}
          stale={
            !allowed || busy || opened.file !== file || opened.newest !== newest || opened.unlock !== unlock
          }
        />
      )}
    </>
  );
}

type Version = Document['versions'][number];
type Change = { kind: 'rename' | 'delete'; file: Version };
const path = '/api/documents/{id}/versions/{version_id}/';

function useUploadStatus(upload: Upload | undefined) {
  const language = useLanguage();
  if (!upload || upload.step === 'done') return;
  const { step, name, outcome } = upload;
  const state = step === 'working' ? workText(language, upload) : language.text(stepTexts[step]);
  const detail = outcome && outcomeText(language, outcome);
  const percent = step === 'sending' || upload.progress?.part !== undefined;
  const amount = !isFinished(upload) && percent ? `${Math.floor(progressOf(upload))}%` : undefined;
  return [name, state, amount, detail].filter(Boolean).join(' · ');
}

function VersionMenu({
  document,
  isSaving,
  hasTextChanges,
  discardText,
}: {
  document: Document;
  isSaving: boolean;
  hasTextChanges: boolean;
  discardText: () => void;
}) {
  const { text } = useLanguage();
  const { dayOf } = useFormats();
  const queries = useQueryClient();
  const { id, versions, user_access: access } = document;
  const { uploads } = useApp();
  const myself = useMyself();
  const canUpload = may(myself, 'add_document') && access?.change;
  const canAttach =
    access?.change &&
    access.delete &&
    (myself.user.is_superuser || document.owner === null || document.owner === myself.user.id);
  const [attaching, setAttaching] = useState(false);
  const upload = useSyncExternalStore(uploads.subscribe, () => {
    const here = uploads.current().filter((one) => one.version?.document === id);
    return here.find((one) => !isFinished(one)) ?? here[0];
  });
  const status = useUploadStatus(upload);
  const running = !!upload && !isFinished(upload);
  const [adding, setAdding] = useState(false);
  const shown = shownVersion(document);
  const current = versions.find((file) => file.id === shown);
  const [next, setNext] = useState<number>();
  const [change, setChange] = useState<Change>();
  const [name, setName] = useState('');
  const form = useId();
  const title = (file: Version) => {
    const number = file.is_root
      ? text('file-original')
      : text('zones-version-name', { number: file.version_index ?? file.id });
    return file.version_label ? [file.version_label, number].join(' · ') : number;
  };
  const entry = (file: Version) => [title(file), dayOf(file.added), file.checksum.slice(0, 8)].join(' · ');
  function select(file: number) {
    // Following the newest file again also lets the next upload appear automatically.
    const choice = file === versions[0]?.id ? undefined : file;
    queries.removeQueries({ queryKey: documentQuery(id, choice).queryKey, exact: true, type: 'inactive' });
    chooseVersion(id, choice);
    if (hasTextChanges) discardText();
    setNext(undefined);
  }
  const action = useMutation({
    mutationFn: async ({ file, kind }: Change) => {
      const params = { path: { id, version_id: file.id } };
      if (kind === 'rename')
        body(await api.PATCH(path, { params, body: { version_label: name.trim() || null } }));
      else body(await api.DELETE(path, { params }));
    },
    onSuccess: async (_, { kind, file }) => {
      if (kind === 'delete') {
        const open = openDocument(id);
        if (open?.version === file.id && !open.entries?.textVersion) chooseVersion(id, undefined);
        void queries.invalidateQueries({ queryKey: [trash] });
      }
      void queries.invalidateQueries({ queryKey: ['documents'] });
      await queries.invalidateQueries({ queryKey: documentQuery(id).queryKey });
      setChange(undefined);
    },
  });
  const busy = action.isPending || isSaving;
  const error = action.error instanceof RequestError ? action.error.reasons.version_label?.[0] : undefined;
  const close = () => {
    if (!action.isPending) setChange(undefined);
  };
  return (
    <>
      {current && (versions.length > 1 || access?.change) && (
        <MenuOf
          aria-label={text('file-versions')}
          button={
            <ActionButton
              aria-label={[`${text('file-versions')} ${versions.length}`, title(current)].join(' · ')}
              isDisabled={busy}
            >
              <span className={styles.word}>{text('file-versions')}</span>{' '}
              <span className={styles.versionCount}>
                <DocumentsIcon />
                {versions.length > 1 && versions.length}
              </span>
            </ActionButton>
          }
          onAction={(key) => {
            if (key === 'upload' && canUpload && !running) setAdding(true);
            if (key === 'attach' && canAttach && !running && !isSaving) setAttaching(true);
            if (key === 'rename' || key === 'delete') {
              action.reset();
              setName(current.version_label ?? '');
              setChange({ kind: key, file: current });
            }
          }}
        >
          <MenuPart
            title={text('file-versions')}
            selectionMode="single"
            disallowEmptySelection
            selectedKeys={[shown]}
            onSelectionChange={(keys) => {
              if (keys === 'all') return;
              const candidate = [...keys][0];
              if (typeof candidate !== 'number' || candidate === shown || busy) return;
              if (hasTextChanges) setNext(candidate);
              else select(candidate);
            }}
          >
            {versions.map((file) => (
              <Action key={file.id} id={file.id} isName>
                {entry(file)}
              </Action>
            ))}
          </MenuPart>
          {access?.change && <ActionLine />}
          {status && (
            <Action id="status" isDisabled isName>
              {status}
            </Action>
          )}
          {canUpload && (
            <Action id="upload" icon={<UploadIcon />} isDisabled={running}>
              {text('file-upload')}
            </Action>
          )}
          {access?.change && (
            <Action id="rename" icon={<EditIcon />}>
              {text('file-rename')}
            </Action>
          )}
          {canAttach && (
            <Action id="attach" isDisabled={running || isSaving}>
              {text('combine-attach')}
            </Action>
          )}
          {access?.change && access.delete && !current.is_root && (
            <Action id="delete" icon={<TrashIcon />} isDisabled={hasTextChanges}>
              {text('file-delete')}
            </Action>
          )}
        </MenuOf>
      )}
      {adding && <UploadVersion id={id} onClose={() => setAdding(false)} />}
      {attaching && <LaterDialog load={loadVersions} ids={[id]} isOpen onClose={() => setAttaching(false)} />}
      {next !== undefined && (
        <RemovalQuestion
          isOpen
          title={text('file-discard-question')}
          confirm={text('file-discard')}
          onClose={() => setNext(undefined)}
          isBusy={busy}
          onConfirm={() => select(next)}
        >
          <p>{text('file-discard-help')}</p>
        </RemovalQuestion>
      )}
      {change?.kind === 'delete' && (
        <RemovalQuestion
          isOpen
          title={text('file-delete')}
          confirm={text('delete-confirm')}
          error={action.error}
          onClose={close}
          isBusy={busy || hasTextChanges}
          onConfirm={() => action.mutate(change)}
        >
          <p>{text('file-delete-ask', { name: entry(change.file) })}</p>
        </RemovalQuestion>
      )}
      {change?.kind === 'rename' && (
        <Dialog
          isOpen
          isForm
          title={text('file-rename')}
          onClose={close}
          actions={
            <>
              <ActionButton main type="submit" form={form} isDisabled={busy}>
                {text('save')}
              </ActionButton>
              <ActionButton isDisabled={action.isPending} onPress={close}>
                {text('cancel')}
              </ActionButton>
            </>
          }
        >
          <form
            id={form}
            onSubmit={(event) => {
              event.preventDefault();
              if (!busy) action.mutate(change);
            }}
          >
            <p>
              <bdi>{entry(change.file)}</bdi>
            </p>
            <TextInputField
              label={text('file-version-name')}
              value={name}
              onChange={setName}
              autoFocus
              isReadOnly={busy}
              hint={text('file-name-help')}
              error={error}
            />
            {action.error && !error && <Failure error={action.error} />}
          </form>
        </Dialog>
      )}
    </>
  );
}

function DownloadMenu({ document }: { document: Document }) {
  const { text } = useLanguage();
  const file = fileOf(document);
  const address = `/api/documents/${document.id}/download/?version=${file.version ?? file.id}`;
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
      {file.hasArchive && (
        <Action href={address} download>
          {text('download-archive')}
        </Action>
      )}
      <Action href={`${address}&original=true`} download>
        {text('download-original')}
      </Action>
      <Action href={`${address}&follow_formatting=true`} download>
        {text('download-named')}
      </Action>
    </MenuOf>
  );
}

const loadShares = async () => (await import('../shares/share-dialog.tsx')).ShareDialog;

/** Opens the dialog with the links for people without an account. */
function ShareButton(props: Pick<ShareDialogProps, 'document' | 'title'>) {
  const { text } = useLanguage();
  // The page can refresh while the browser loads the dialog.
  const [file, choose] = useState<ShownFile>();
  return (
    <>
      <IconButton
        label={text('share-title')}
        icon={<LinkIcon />}
        onPress={() => choose(fileOf(props.document))}
      />
      <LaterDialog<ShareDialogProps>
        {...props}
        load={loadShares}
        file={file ?? fileOf(props.document)}
        isOpen={file !== undefined}
        onClose={() => choose(undefined)}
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

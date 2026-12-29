import { useEffect, useEffectEvent, useState } from 'react';
import { type Document, RequestError } from '../../api/client.ts';
import { may } from '../../pages/table.ts';
import { ActionButton, IconButton } from '../../parts/button.tsx';
import { CheckField } from '../../parts/check-field.tsx';
import { Dialog } from '../../parts/dialog.tsx';
import { TrashIcon, TurnLeftIcon, TurnRightIcon } from '../../parts/icons.tsx';
import { Loading } from '../../parts/loading.tsx';
import { Failure, Message } from '../../parts/message.tsx';
import { OrderList } from '../../parts/order-list.tsx';
import { QuestionChange } from '../../parts/removal-question.tsx';
import { SelectField } from '../../parts/select-field.tsx';
import { useUnsaved } from '../../parts/unsaved.tsx';
import { useMyself, usePreference } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import { newsFor, useSending } from '../bulk/use-sending.ts';
import styles from './editor.module.css';
import { Picture, useOriginal } from './pictures.tsx';
import { arranged, change, original, plan, type Sheet } from './plan.ts';

const focusTitle = (element: HTMLParagraphElement | null) => element?.focus();

interface Props {
  source: { file: number; newest: number; unlock: boolean };
  document: Document;
  stale: boolean;
  isOpen: boolean;
  onClose: () => void;
}

export function Editor({ source: { file, newest, unlock }, document, stale, isOpen, onClose }: Props) {
  const { text } = useLanguage();
  const { id } = document;
  const preference = usePreference('document_editing.default_edit_mode');
  const canAdd = may(useMyself(), 'add_document');
  const canDelete = !!document.user_access?.delete;
  const native = usePreference('document_details.native_pdf_viewer');
  const result = useOriginal(id, file, unlock);
  const book = result && 'book' in result ? result.book : undefined;
  const loadError = result && 'error' in result ? result.error : undefined;
  const [sheets, setSheets] = useState<Sheet[]>();
  const total = book?.numPages ?? 0;
  const pages = sheets ?? original(total);
  const { operations, changed, parts } = plan(pages, total);
  const [mode, setMode] = useState<'create' | 'update'>(unlock ? 'update' : preference);
  const [copy, setCopy] = useState(true);
  const [trash, setTrash] = useState(false);
  const version = parts < 2 && (!canAdd || mode === 'update');
  const [review, setReview] = useState(unlock);
  const [discard, setDiscard] = useState(false);
  const [touched, setTouched] = useState(false);
  const close = () => {
    sending.end();
    onClose();
  };
  const sending = useSending(close);
  const begin = useEffectEvent(() => {
    sending.begin({ chosen: { isAll: false, ids: new Set([id]) }, filters: {}, count: 1 });
  });
  useEffect(() => {
    begin();
  }, []);
  const committed = sending.isBusy || sending.news?.text === 'pdf-unanswered';
  const dirty = (changed || touched) && !committed;
  useUnsaved(dirty, `/documents/${id}`);
  const refused = stale || (sending.error instanceof RequestError && sending.error.status === 404);
  const ready =
    !refused &&
    !!sending.target &&
    !sending.isBusy &&
    (unlock || (!!book && parts > 0)) &&
    (canAdd || version);
  const confirm = () => {
    if (!ready || !sending.target) return;
    sending.send(
      {
        kind: 'pdf',
        document: id,
        file,
        newest,
        operations: unlock ? null : operations,
        version,
        copy,
        remove: !version && canDelete && trash,
      },
      sending.target,
    );
  };
  const cancel = () => {
    if (dirty) setDiscard(true);
    else close();
  };
  const edit = (action: Parameters<typeof change>[1], number?: number) =>
    setSheets(change(pages, action, number));
  const all = pages.every((page) => page.selected);
  const some = pages.some((page) => page.selected);
  const count = text('pdf-count', { pages: pages.length, parts });
  return (
    <>
      <Dialog
        isForm
        isWide
        isOpen={isOpen}
        onClose={cancel}
        title={unlock ? text('pdf-unlock') : review ? text('pdf-review') : text('pdf-edit')}
        actions={
          <>
            {review ? (
              <>
                <ActionButton main isDisabled={!ready} onPress={confirm}>
                  {text('pdf-confirm')}
                </ActionButton>
                {!unlock && (
                  <ActionButton isDisabled={sending.isBusy} onPress={() => setReview(false)}>
                    {text('pdf-back')}
                  </ActionButton>
                )}
              </>
            ) : (
              <ActionButton main isDisabled={!ready} onPress={() => setReview(true)}>
                {text('pdf-next')}
              </ActionButton>
            )}
            <ActionButton onPress={cancel}>{text(committed ? 'close' : 'cancel')}</ActionButton>
          </>
        }
      >
        <p tabIndex={-1} key={String(review)} ref={focusTitle}>
          <bdi>{document.title}</bdi>
          {' · '}
          {file === id
            ? text('file-original')
            : text('zones-version-name', {
                number: document.versions.find((one) => one.id === file)?.version_index ?? file,
              })}
        </p>
        {sending.isBusy && <Message kind="info">{text('pdf-continues')}</Message>}
        <QuestionChange change={newsFor(sending, new Map(), text)} />
        {refused ? (
          <Message kind="alarm">{text('pdf-changed')}</Message>
        ) : sending.error ? (
          <Failure error={sending.error} />
        ) : null}
        {review ? (
          <>
            {unlock ? <p>{text('pdf-unlock-help')}</p> : <p>{count}</p>}
            <SelectField<'create' | 'update'>
              label={text('pdf-result')}
              value={version ? 'update' : 'create'}
              onChange={(choice) => {
                setMode(choice);
                setTouched(true);
                setTrash(false);
              }}
              isReadOnly={sending.isBusy}
              groups={[
                {
                  title: '',
                  options: [
                    { id: 'create', label: text('pdf-create'), isDisabled: !canAdd },
                    { id: 'update', label: text('pdf-version'), isDisabled: parts > 1 },
                  ],
                },
              ]}
              hint={parts > 1 ? text('pdf-split-help') : undefined}
            />
            {version ? (
              <>
                <p>{text('pdf-keep')}</p>
                <p>{text('pdf-shared')}</p>
              </>
            ) : (
              <>
                <CheckField
                  label={text('pdf-copy')}
                  value={copy}
                  isReadOnly={sending.isBusy}
                  onChange={(value) => {
                    setCopy(value);
                    setTouched(true);
                  }}
                />
                {canDelete ? (
                  <CheckField
                    label={text('pdf-trash')}
                    value={trash}
                    isReadOnly={sending.isBusy}
                    onChange={(value) => {
                      setTrash(value);
                      setTouched(true);
                    }}
                  />
                ) : (
                  <p>{text('pdf-leave')}</p>
                )}
              </>
            )}
            {sending.isBusy && <Loading />}
          </>
        ) : !book ? (
          loadError ? (
            <Message kind="alarm">
              {loadError === 'pdf-enter' && native
                ? text('pdf-native', { setting: text('viewer-native') })
                : text(loadError)}
            </Message>
          ) : (
            <Loading />
          )
        ) : (
          <>
            <p>{text('pdf-original')}</p>
            <div className={styles.actions}>
              <ActionButton
                isDisabled={!pages.length}
                onPress={() => setSheets(pages.map((page) => ({ ...page, selected: !all })))}
              >
                {text(all && pages.length ? 'pdf-none' : 'pdf-all')}
              </ActionButton>
              <IconButton
                label={text('pdf-many-left')}
                icon={<TurnLeftIcon />}
                isDisabled={!some}
                onPress={() => edit(-90)}
              />
              <IconButton
                label={text('pdf-many-right')}
                icon={<TurnRightIcon />}
                isDisabled={!some}
                onPress={() => edit(90)}
              />
              <IconButton
                label={text('pdf-many-remove')}
                icon={<TrashIcon />}
                isDisabled={!some}
                onPress={() => edit('remove')}
              />
              <ActionButton isDisabled={!sheets} onPress={() => setSheets(undefined)}>
                {text('pdf-reset')}
              </ActionButton>
            </div>
            {pages.length > 0 && (
              <OrderList
                label={text('pdf-order')}
                onOrder={(order) => setSheets(arranged(order, pages))}
                entries={pages.map(({ page: number, rotate, split, selected }, index) => {
                  const title = text('pdf-page', { number });
                  const part = (operations[index]?.doc ?? 0) + 1;
                  return {
                    id: number,
                    title,
                    content: () => (
                      <div className={styles.page} data-split={split || undefined}>
                        <div className={styles.picture}>
                          <Picture book={book} number={number} turn={rotate} />
                        </div>
                        <div className={styles.actions}>
                          <CheckField
                            label={title}
                            value={selected}
                            onChange={() => edit('select', number)}
                          />
                          {parts > 1 && <strong>{text('pdf-part', { number: part })}</strong>}
                          {rotate !== 0 && <span>{`${rotate}°`}</span>}
                        </div>
                        <div className={styles.actions}>
                          <IconButton
                            label={text('pdf-left', { number })}
                            icon={<TurnLeftIcon />}
                            onPress={() => edit(-90, number)}
                          />
                          <IconButton
                            label={text('pdf-right', { number })}
                            icon={<TurnRightIcon />}
                            onPress={() => edit(90, number)}
                          />
                          <IconButton
                            label={text('pdf-remove', { number })}
                            icon={<TrashIcon />}
                            onPress={() => edit('remove', number)}
                          />
                          {canAdd && index < pages.length - 1 && (
                            <ActionButton onPress={() => edit('split', number)}>
                              {text(split ? 'pdf-uncut' : 'pdf-cut', { number })}
                            </ActionButton>
                          )}
                        </div>
                      </div>
                    ),
                  };
                })}
              />
            )}
            <p role="status">{pages.length ? count : text('pdf-empty')}</p>
          </>
        )}
      </Dialog>
      {discard && (
        <Dialog
          isAlert
          isOpen
          title={text('pdf-discard')}
          onClose={() => setDiscard(false)}
          actions={
            <>
              <ActionButton main autoFocus onPress={() => setDiscard(false)}>
                {text('pdf-continue')}
              </ActionButton>
              <ActionButton onPress={close}>{text('pdf-close')}</ActionButton>
            </>
          }
        >
          <p>{text('pdf-leave')}</p>
        </Dialog>
      )}
    </>
  );
}

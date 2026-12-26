import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { may } from '../../pages/table.ts';
import { ActionButton } from '../../parts/button.tsx';
import { CheckField } from '../../parts/check-field.tsx';
import { Dialog } from '../../parts/dialog.tsx';
import { Loading } from '../../parts/loading.tsx';
import { Failure, Message } from '../../parts/message.tsx';
import { OrderList } from '../../parts/order-list.tsx';
import { QuestionChange, type QuestionNews } from '../../parts/removal-question.tsx';
import { SelectField } from '../../parts/select-field.tsx';
import { useMyself } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import { fileOf } from '../../viewer/file.ts';
import { Thumbnail } from '../list/parts.tsx';
import styles from './join-dialog.module.css';
import type { PageChange } from './pages.ts';
import { type ChosenDocument, chosenQuery } from './request.ts';

const none = 'none';

/** Whether the pages of a document can be in the joined file, as far as its type says it. */
function partOf(document: ChosenDocument, takesArchive: boolean): 'original' | 'archive' | undefined {
  const { type, hasArchive } = fileOf(document);
  if (type === 'application/pdf') return 'original';
  return takesArchive && hasArchive ? 'archive' : undefined;
}

/** Makes one new document with the pages of the selected ones. */
export function JoinDialog({
  ids,
  isOpen,
  isBusy,
  error,
  change,
  onSend,
  onClose,
  onFocusLost,
}: {
  /** In the order of the selection. */
  ids: readonly number[];
  isOpen: boolean;
  isBusy: boolean;
  error: unknown;
  change: QuestionNews | undefined;
  onSend: (change: Extract<PageChange, { kind: 'join' }>) => void;
  onClose: () => void;
  onFocusLost: () => void;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const [wanted, setWanted] = useState(ids);
  const [like, setLike] = useState<number | null>(null);
  const [takesArchive, setTakesArchive] = useState(false);
  const [removesOld, setRemovesOld] = useState(false);

  const { data, error: loadError } = useQuery(chosenQuery(ids));
  // Somebody can delete a document while the dialog is open.
  const documents = wanted.flatMap((id) => data?.get(id) ?? []);
  const order = documents.map(({ id }) => id);
  const titleOf = ({ id, title }: ChosenDocument) => title || text('untitled', { id: String(id) });
  const parts = documents.filter((document) => partOf(document, takesArchive));
  const isForeign = ({ owner, user_can_change }: ChosenDocument) =>
    owner === null ? !user_can_change : owner !== myself.user.id;
  const keepReason = !may(myself, 'delete_document')
    ? text('join-may-not-delete')
    : !myself.user.is_superuser && documents.some(isForeign)
      ? text('join-not-owner')
      : undefined;
  const isReady = data !== undefined && parts.length > 1;
  const removes = removesOld && keepReason === undefined;
  /** Their originals are nowhere in the new document. */
  const scans = parts.filter((document) => partOf(document, takesArchive) === 'archive').length;
  const send = () =>
    onSend({
      kind: 'join',
      order,
      like: like !== null && order.includes(like) ? like : null,
      takesArchive,
      removesOld: removes,
    });

  return (
    <Dialog
      isForm
      title={text('join-question', { count: data ? documents.length : ids.length })}
      isOpen={isOpen}
      onClose={onClose}
      onFocusLost={onFocusLost}
      actions={
        <>
          <ActionButton main isDisabled={isBusy || !isReady} onPress={send}>
            {text('join-confirm')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <QuestionChange change={change} />
      {!data && (loadError ? <Failure error={loadError} /> : <Loading />)}
      {data && (
        <>
          <p>{text('join-help')}</p>
          {documents.length < ids.length && (
            <Message kind="info">{text('join-gone', { count: ids.length - documents.length })}</Message>
          )}
          <OrderList
            label={text('join-order')}
            entries={documents.map((document) => {
              const part = partOf(document, takesArchive);
              return {
                id: document.id,
                title: titleOf(document),
                picture: (
                  <span className={styles.picture} data-out={!part || undefined}>
                    <Thumbnail document={document} />
                  </span>
                ),
                note: part !== 'original' && (
                  <span className={styles.note}>{text(part ? 'join-with-archive' : 'join-left-out')}</span>
                ),
              };
            })}
            onOrder={setWanted}
          />
          {parts.length < 2 && <Message kind="info">{text('join-too-few-files')}</Message>}
          <SelectField
            label={text('join-like')}
            hint={text('join-like-help')}
            value={like !== null && order.includes(like) ? String(like) : none}
            onChange={(id) => setLike(id === none ? null : Number(id))}
            groups={[
              {
                title: text('join-like'),
                options: [
                  { id: none, label: text('join-like-none') },
                  ...documents.map((document, index) => ({
                    id: String(document.id),
                    label: text('join-like-one', { position: index + 1, title: titleOf(document) }),
                  })),
                ],
              },
            ]}
          />
          <CheckField
            label={text('join-archive')}
            hint={text('join-archive-help')}
            value={takesArchive}
            onChange={setTakesArchive}
          />
          <CheckField
            label={text('join-remove')}
            hint={keepReason ?? text('join-remove-help')}
            value={removes}
            onChange={setRemovesOld}
            isReadOnly={keepReason !== undefined}
          />
          {removes && scans > 0 && <Message kind="info">{text('join-scans', { count: scans })}</Message>}
        </>
      )}
      {error != null && <Failure error={error} />}
    </Dialog>
  );
}

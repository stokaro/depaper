import { useQuery } from '@tanstack/react-query';
import { useEffect, useEffectEvent, useState, useSyncExternalStore } from 'react';
import { may } from '../../pages/table.ts';
import { ActionButton } from '../../parts/button.tsx';
import { ChoiceField, type Typed } from '../../parts/choice-fields.tsx';
import { Dialog } from '../../parts/dialog.tsx';
import { TextInputField } from '../../parts/fields.tsx';
import { Loading } from '../../parts/loading.tsx';
import { Failure, Message } from '../../parts/message.tsx';
import { OrderList } from '../../parts/order-list.tsx';
import { QuestionChange } from '../../parts/removal-question.tsx';
import { SelectField } from '../../parts/select-field.tsx';
import { useTitleSearch } from '../../parts/title-search.tsx';
import { useApp, useMyself } from '../../start/app.tsx';
import { useLanguage } from '../../text/language.tsx';
import { isFinished } from '../../uploads/store.ts';
import { openDocuments, subscribeToOpen } from '../open/kept.ts';
import { openDocument } from '../open/list.ts';
import { type ChosenDocument, chosenQuery } from './request.ts';
import { newsFor, useSending } from './use-sending.ts';

/** One ID opens the search on a document. Several come from a selection in the list. */
export function VersionsDialog({
  ids,
  isOpen,
  onClose,
  onAnswer,
  onFocusLost,
}: {
  ids: readonly number[];
  isOpen: boolean;
  onClose: () => void;
  onAnswer?: () => void;
  onFocusLost?: () => void;
}) {
  const { text } = useLanguage();
  const myself = useMyself();
  const { uploads } = useApp();
  const attach = ids.length === 1;
  const [root, keep] = useState(ids[0]);
  const [wanted, setWanted] = useState(ids);
  const [extra, setExtra] = useState<number | null>(null);
  const [typed, type] = useState<Typed>();
  const [label, setLabel] = useState('');
  const { items, ...search } = useTitleSearch(typed, { without: root, needsChange: true, withDate: true });
  const all = attach && extra !== null ? [...ids, extra] : ids;
  const { data, error, isFetching } = useQuery(chosenQuery(all));
  // Two revisions of the same letter can have the same title and date.
  const identify = (id: number, name: string) =>
    [text('document-number', { id: String(id) }), name].filter(Boolean).join(' · ');
  const titleOf = ({ id, title }: ChosenDocument) => identify(id, title);
  const choices = items?.map(({ id, name }) => ({ id, name: identify(id, name) }));
  const documents = all.flatMap((id) => data?.get(id) ?? []);
  const first = root !== undefined && data?.get(root);
  const other = extra !== null && data?.get(extra);
  const chosen = other ? { id: other.id, name: titleOf(other) } : undefined;
  const order = attach ? (extra === null ? [] : [extra]) : wanted.filter((id) => id !== root);
  const drafts = useSyncExternalStore(subscribeToOpen, openDocuments);
  const uploading = useSyncExternalStore(uploads.subscribe, () =>
    uploads.current().some((one) => one.version && all.includes(one.version.document) && !isFinished(one)),
  );
  function refusal() {
    if (documents.length !== all.length) return text('combine-gone');
    if (
      !may(myself, 'change_document') ||
      !may(myself, 'delete_document') ||
      documents.some(
        (one) =>
          !one.user_can_change ||
          (!myself.user.is_superuser && one.owner !== null && one.owner !== myself.user.id),
      )
    )
      return text('combine-owner');
    if (drafts.some((one) => one.entries && all.includes(one.id))) return text('combine-unsaved');
    if (uploading) return text('combine-uploading');
    if (documents.some((one) => one.id !== root && one.versions.length > 1)) return text('combine-several');
  }
  const reason = data && refusal();
  const close = () => {
    sending.end();
    onClose();
  };
  const sending = useSending(close, onAnswer);
  const begin = useEffectEvent(() =>
    sending.begin({
      chosen: { isAll: false, ids: new Set(ids) },
      filters: {},
      count: attach ? 2 : ids.length,
    }),
  );
  useEffect(() => {
    if (isOpen) begin();
  }, [isOpen]);
  const ready =
    sending.target &&
    !sending.isBusy &&
    !isFetching &&
    !error &&
    !reason &&
    first &&
    !typed &&
    order.length > 0;
  function send() {
    if (ready && root !== undefined && sending.target)
      sending.send(
        {
          kind: 'versions',
          root,
          order,
          label: order.length === 1 ? label.trim() : '',
          selected: openDocument(root)?.version,
        },
        { ...sending.target, chosen: { isAll: false, ids: new Set(all) } },
      );
  }
  return (
    <Dialog
      isForm
      title={attach ? text('combine-attach') : text('combine-versions')}
      isOpen={isOpen}
      onClose={close}
      onFocusLost={onFocusLost}
      actions={
        <>
          <ActionButton main isDisabled={!ready} onPress={send}>
            {text('combine-confirm')}
          </ActionButton>
          <ActionButton onPress={close}>{text('cancel')}</ActionButton>
        </>
      }
    >
      <QuestionChange change={newsFor(sending, new Map(), text)} />
      {attach && (
        <ChoiceField
          label={text('combine-search')}
          value={extra}
          items={typed || !chosen ? choices : [chosen]}
          typed={typed}
          onTyped={(input) => {
            type(input);
            if (input) {
              setExtra(null);
              setLabel('');
            }
          }}
          onChange={(id) => {
            setExtra(id);
            setLabel('');
          }}
          search={{ ...search, chosen }}
        />
      )}
      {error ? (
        <Failure error={error} />
      ) : !data ? (
        <Loading />
      ) : (
        <>
          {!attach && root !== undefined && documents.length === all.length && (
            <>
              <SelectField
                label={text('combine-root')}
                value={String(root)}
                onChange={(id) => {
                  keep(Number(id));
                  setLabel('');
                }}
                groups={[
                  {
                    title: text('combine-root'),
                    options: documents.map((one) => ({ id: String(one.id), label: titleOf(one) })),
                  },
                ]}
              />
              <p>{text('combine-order-help')}</p>
              <OrderList
                label={text('combine-order')}
                entries={order.flatMap((id) => {
                  const one = data.get(id);
                  return one ? [{ id, title: titleOf(one) }] : [];
                })}
                onOrder={(next) => setWanted([root, ...next])}
              />
            </>
          )}
          {order.length === 1 && (
            <TextInputField label={text('file-upload-name')} value={label} onChange={setLabel} />
          )}
          {first && <p>{text('combine-fields', { title: titleOf(first) })}</p>}
          <p>{text('combine-access')}</p>
          <p>{text('combine-final')}</p>
          {reason && <Message kind="alarm">{reason}</Message>}
        </>
      )}
      {sending.error && <Failure error={sending.error} />}
    </Dialog>
  );
}

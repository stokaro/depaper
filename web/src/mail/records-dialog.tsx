import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton } from '../parts/button.tsx';
import { type ChoiceColumn, ChoiceTable } from '../parts/choice-table.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { AlarmIcon, CheckIcon, InfoIcon, TrashIcon } from '../parts/icons.tsx';
import { ListLine } from '../parts/list-line.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, Message } from '../parts/message.tsx';
import { useRowSelection } from '../parts/row-selection.ts';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { useMyself } from '../start/app.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import styles from './mail.module.css';
import {
  forgetMails,
  isMissing,
  loadMailAgain,
  type MailRecord,
  mailRecordsQuery,
  recordsOnPage,
} from './requests.ts';
import { hasNoDate } from './rule.ts';

const results: Record<
  string,
  { text: PlainMessageId; icon: typeof CheckIcon; look: 'good' | 'alarm' | 'soft' }
> = {
  SUCCESS: { text: 'mail-result-good', icon: CheckIcon, look: 'good' },
  FAILED: { text: 'mail-result-failed', icon: AlarmIcon, look: 'alarm' },
  PROCESSED_WO_CONSUMPTION: { text: 'mail-result-nothing', icon: InfoIcon, look: 'soft' },
};

interface Props {
  rule: number;
  name: string;
  isOpen: boolean;
  onClose: () => void;
}

/** What happened to each mail that a rule has taken. */
export const MailRecordsDialog = (props: Props) => (props.isOpen ? <OpenDialog {...props} /> : null);

const none: MailRecord[] = [];

function OpenDialog({ rule, name, onClose }: Props) {
  const { text } = useLanguage();
  const formats = useFormats();
  const myself = useMyself();
  const isPhone = useNarrow('phone');
  const queries = useQueryClient();
  const mayDelete = may(myself, 'delete_processedmail');
  const [page, setPage] = useState(1);
  const list = useQuery({ ...mailRecordsQuery(rule, page), placeholderData: keepPreviousData, staleTime: 0 });
  const { data, error } = list;
  const records = data?.results ?? none;
  const count = data?.count ?? 0;
  const pages = Math.ceil(count / recordsOnPage);
  const selection = useRowSelection(records.map(({ id }) => id));
  const [isAsking, setAsking] = useState(false);
  /** The button comes back after the question, and the focus with it. */
  const [hasAsked, setAsked] = useState(false);
  // The records of the last page can go away.
  const isBeyond = page > 1 && isMissing(error);
  useEffect(() => {
    if (isBeyond) setPage(1);
  }, [isBeyond]);
  const forget = useMutation({
    mutationFn: forgetMails,
    onSuccess: (_, ids) => {
      notify({ kind: 'good', text: text('mail-records-deleted', { count: ids.length }) });
      setAsking(false);
      selection.clear();
    },
    onSettled: () => loadMailAgain(queries),
  });

  const result = ({ status }: MailRecord) => {
    const { text: words, icon: Icon, look } = results[status] ?? results.PROCESSED_WO_CONSUMPTION ?? {};
    if (!words || !Icon || !look) return status;
    return (
      <span className={`${styles.result} ${styles[look]}`}>
        <Icon />
        {text(words)}
      </span>
    );
  };
  const received = ({ received: time }: MailRecord) =>
    hasNoDate(time) ? text('mail-no-date') : formats.time(time);
  const subject = (record: MailRecord) => (
    <div className={styles.subject}>
      <span dir="auto">{record.subject || text('mail-no-subject')}</span>
      {isPhone && <span className={styles.soft}>{received(record)}</span>}
    </div>
  );
  const columns: ChoiceColumn<MailRecord>[] = [
    { id: 'subject', title: text('mail-subject'), width: 'minmax(0, 3fr)', isName: true, cell: subject },
    ...(isPhone
      ? []
      : ([
          // Many mails have the same subject, so the time belongs to the name of the row.
          {
            id: 'received',
            title: text('mail-received'),
            width: '8rem',
            isName: true,
            cell: (record) => <span className={styles.time}>{received(record)}</span>,
          },
          {
            id: 'processed',
            title: text('mail-processed'),
            width: '8rem',
            cell: ({ processed }) => <span className={styles.time}>{formats.time(processed)}</span>,
          },
        ] satisfies ChoiceColumn<MailRecord>[])),
    {
      id: 'result',
      title: text('mail-result'),
      width: isPhone ? 'minmax(0, 3fr)' : 'minmax(0, 4fr)',
      cell: (record) => (
        <div className={styles.subject}>
          {result(record)}
          {record.error && <Reason>{record.error}</Reason>}
        </div>
      ),
    },
  ];
  const { ids } = selection;
  const question = isAsking && ids.length > 0 && (
    // It takes the place of the buttons, so that no second dialog opens above this one.
    <Message
      kind="alarm"
      actions={
        <>
          <ActionButton isDisabled={forget.isPending} onPress={() => forget.mutate(ids)}>
            {text('delete')}
          </ActionButton>
          <ActionButton autoFocus onPress={() => setAsking(false)}>
            {text('cancel')}
          </ActionButton>
        </>
      }
    >
      {text('mail-records-ask', { count: ids.length })}
    </Message>
  );
  return (
    <Dialog
      isWide
      title={text('mail-records-of', { name })}
      isOpen
      onClose={onClose}
      actions={
        question || (
          <>
            {mayDelete && count > 0 && (
              <ActionButton
                autoFocus={hasAsked}
                isDisabled={!ids.length || forget.isPending}
                onPress={() => {
                  // "Delete" comes to the place of this button.
                  ignoreSecondClick();
                  setAsking(true);
                  setAsked(true);
                }}
              >
                <TrashIcon />
                {text('mail-records-delete')}
              </ActionButton>
            )}
            <ActionButton onPress={onClose}>{text('close')}</ActionButton>
          </>
        )
      }
    >
      {error && !isBeyond && <Failure error={error} onRetry={() => void list.refetch()} />}
      {list.isPending && <Loading />}
      {data && count === 0 && (
        <EmptyState title={text('mail-records-none')}>
          <p>{text('mail-records-none-help')}</p>
        </EmptyState>
      )}
      {count > 0 && (
        <>
          <ChoiceTable<MailRecord>
            label={text('mail-records')}
            items={records}
            columns={columns}
            nameOf={(record) => record.subject || text('mail-no-subject')}
            selection={selection}
            isFixed={() => !mayDelete}
          />
          <ListLine isBusy={list.isPlaceholderData} page={page} pages={pages} onPage={setPage}>
            {ids.length
              ? text('labels-selected', { selected: ids.length, count })
              : text('mail-records-count', { count })}
          </ListLine>
          {forget.error && <Failure error={forget.error} />}
        </>
      )}
    </Dialog>
  );
}

/** So many letters stand in the list. Everything longer opens. */
const shortReason = 80;

function Reason({ children }: { children: string }) {
  if (children.length <= shortReason) return <span dir="auto">{children}</span>;
  return (
    <details className={styles.reason}>
      <summary dir="auto">{`${children.slice(0, shortReason).trimEnd()}…`}</summary>
      <p dir="auto">{children}</p>
    </details>
  );
}

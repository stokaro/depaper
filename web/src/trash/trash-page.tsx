import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef, useState } from 'react';
import { ProgressBar } from 'react-aria-components';
import { useSearchParams } from 'react-router';
import { RequestError } from '../api/client.ts';
import { allInTrash, type TrashEntry, trashPageSize, trashQuery } from '../api/queries.ts';
import { pageFrom, withPage } from '../documents/list-address.ts';
import { useKeys } from '../keys/use-keys.ts';
import { notify } from '../notices/store.ts';
import { may } from '../pages/table.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { type ChoiceColumn, ChoiceTable } from '../parts/choice-table.tsx';
import { focusContent } from '../parts/focus.ts';
import { useIsHere } from '../parts/here.ts';
import { RestoreIcon, TrashIcon } from '../parts/icons.tsx';
import { ListLine } from '../parts/list-line.tsx';
import { Loading } from '../parts/loading.tsx';
import { useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, Message, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { useRowSelection } from '../parts/row-selection.ts';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { PreviewControl } from '../viewer/preview-control.tsx';
import { daysInTrash, daysLeft } from './days.ts';
import styles from './trash-page.module.css';
import { restore } from './undo.ts';
import { type Order, useTrashWork } from './use-work.ts';
import { atOnce } from './work.ts';

const none: TrashEntry[] = [];

type Chosen = Pick<TrashEntry, 'id' | 'root_document'>;
const isVersion = ({ root_document }: Chosen | TrashEntry) => root_document !== null;

/** The user has chosen exactly these, whatever happens to the trash meanwhile. */
const orderFor = (action: Order['action'], chosen: readonly Chosen[], entry?: TrashEntry): Order => ({
  action,
  ids: chosen.map(({ id }) => id),
  versions: chosen.filter(isVersion).length,
  entry,
});

export function TrashPage() {
  const { text } = useLanguage();
  const [address, setAddress] = useSearchParams();
  const page = pageFrom(address);
  const list = useQuery(trashQuery(page));
  const { data, error } = list;
  const entries = data?.entries ?? none;
  const count = data?.count ?? 0;
  const pages = Math.ceil(count / trashPageSize);
  const delay = daysInTrash(useMyself().settings);
  const selection = useRowSelection(entries.map(({ id }) => id));
  const app = useApp();
  const { work, start } = useTrashWork();
  const failureText = useFailureText();

  const isHere = useIsHere('/trash', false);
  const isBeyond = page > 1 && error instanceof RequestError && error.kind === 'missing';
  useEffect(() => {
    if (isBeyond && isHere()) setAddress((current) => withPage(current, 1), { replace: true });
  }, [isBeyond, isHere, setAddress]);
  const goTo = (next: number) => setAddress((current) => withPage(current, next));

  const myself = useMyself();
  const mayDelete = may(myself, 'delete_document') && may(myself, 'view_document');
  const isFixed = ({ user_access }: Pick<TrashEntry, 'user_access'>) =>
    !mayDelete || user_access?.delete !== true;
  const hasActions = entries.some((entry) => !isFixed(entry));
  // The buttons go away with the last document, and when somebody takes the right away.
  const hadActions = useRef(false);
  useEffect(() => {
    if (hadActions.current && !hasActions && document.activeElement === document.body) focusContent();
    hadActions.current = hasActions;
  }, [hasActions]);

  const [question, setQuestion] = useState<Order>();
  const [isAsking, setAsking] = useState(false);
  const [isCounting, setCounting] = useState(false);
  const ask = (chosen: readonly Chosen[], entry?: TrashEntry, action: Order['action'] = 'empty') => {
    setQuestion(orderFor(action, chosen, entry));
    setAsking(true);
  };
  // The question says a number, and exactly these entries go. What comes to the trash after that stays.
  const askForAll = async (action: Order['action']) => {
    setCounting(true);
    try {
      const all = await allInTrash();
      if (!isHere()) return;
      // One document of somebody else would stop the restore of the others.
      const chosen = action === 'restore' ? all.filter((entry) => !isFixed(entry)) : all;
      if (chosen.length) ask(chosen, undefined, action);
      else void list.refetch();
    } catch (failure) {
      notify({ kind: 'alarm', text: failureText(failure) });
    } finally {
      setCounting(false);
    }
  };

  const chosen = entries.filter(({ id }) => selection.ids.includes(id));
  const onlyOne = chosen.length === 1 ? chosen[0] : undefined;
  const isWaiting = list.isPending || list.isPlaceholderData || isBeyond;
  const isBusy = !!work || isCounting;

  useKeys(text('title-trash'), [
    { key: 'Escape', meaning: text('select-nothing'), run: selection.clear },
    { key: 'Mod+Forward', meaning: text('next-page'), run: () => page < pages && goTo(page + 1) },
    { key: 'Mod+Back', meaning: text('previous-page'), run: () => page > 1 && goTo(page - 1) },
  ]);

  const status = () => {
    if (work?.action === 'restore') return text('trash-restoring');
    if (work) return text('trash-deleting', { done: work.done, total: work.total });
    if (selection.ids.length) return text('documents-selected', { selected: selection.ids.length, count });
    return text('document-count', { count });
  };

  return (
    <Page
      title={text('title-trash')}
      actions={
        hasActions && (
          <>
            <ActionButton isDisabled={isBusy} onPress={() => askForAll('restore')}>
              {text('trash-restore-all')}
            </ActionButton>
            <ActionButton isDisabled={isBusy} onPress={() => askForAll('empty')}>
              {text('trash-empty')}
            </ActionButton>
          </>
        )
      }
    >
      <p>{delay === undefined ? text('trash-help-off') : text('trash-help', { days: delay })}</p>
      {(!mayDelete || entries.some(isFixed)) && !isWaiting && (
        <Message kind="info">{text('trash-read-only')}</Message>
      )}
      {work && work.action === 'empty' && work.total > atOnce && <Progress {...work} />}
      {list.isError && !isBeyond && <Failure error={error} onRetry={() => void list.refetch()} />}
      {list.isPending && <Loading />}
      {data && count === 0 && !isWaiting && (
        <EmptyState title={text('trash-is-empty')}>
          <p>{text('trash-is-empty-help')}</p>
        </EmptyState>
      )}
      {count > 0 && (
        <div className={styles.list} aria-busy={isWaiting}>
          {hasActions && (
            // biome-ignore lint/a11y/useSemanticElements: a fieldset is for a form
            <div role="group" aria-label={text('trash-selected')} className={styles.tools}>
              <ActionButton
                isDisabled={isBusy || !chosen.length}
                onPress={() => start(orderFor('restore', chosen, onlyOne))}
              >
                <RestoreIcon />
                {text('trash-restore-selected')}
              </ActionButton>
              <ActionButton isDisabled={isBusy || !chosen.length} onPress={() => ask(chosen, onlyOne)}>
                <TrashIcon />
                {text('trash-delete-selected')}
              </ActionButton>
            </div>
          )}
          <Entries
            entries={entries}
            selection={selection}
            delay={delay}
            now={list.dataUpdatedAt}
            isFixed={isFixed}
            isBusy={isBusy}
            onRestore={(entry) => start(orderFor('restore', [entry], entry))}
            onDelete={(entry) => ask([entry], entry)}
          />
          <ListLine isBusy={isWaiting} page={page} pages={pages} onPage={goTo}>
            {status()}
          </ListLine>
        </div>
      )}
      <Asking
        question={question}
        isOpen={isAsking}
        onClose={() => setAsking(false)}
        onConfirm={() => {
          setAsking(false);
          if (question?.action === 'restore')
            void restore(app, { ids: question.ids, areVersions: question.versions === question.ids.length });
          else if (question) start(question);
        }}
      />
    </Page>
  );
}

function Entries({
  entries,
  selection,
  delay,
  now,
  isFixed,
  isBusy,
  onRestore,
  onDelete,
}: {
  entries: TrashEntry[];
  selection: ReturnType<typeof useRowSelection>;
  /** Without it, nothing leaves the trash by itself. */
  delay: number | undefined;
  now: number;
  isFixed: (entry: TrashEntry) => boolean;
  isBusy: boolean;
  onRestore: (entry: TrashEntry) => void;
  onDelete: (entry: TrashEntry) => void;
}) {
  const { text } = useLanguage();
  const { dayOf } = useFormats();
  const isPhone = useNarrow('phone');
  const isSmall = useNarrow('small');
  const titleOf = (entry: TrashEntry) =>
    entry.title || text('untitled', { id: String(entry.root_document ?? entry.id) });
  const left = ({ deleted_at }: TrashEntry) => {
    if (delay === undefined || deleted_at === null) return undefined;
    const days = daysLeft(Date.parse(deleted_at), delay, now);
    if (days === 0) return text('trash-due');
    return days === 1 ? text('trash-last-day') : text('trash-days', { days });
  };
  const title = (entry: TrashEntry) => (
    <div className={styles.title}>
      <bdi>{titleOf(entry)}</bdi>
      {isVersion(entry) && (
        <span className={styles.more}>
          {entry.original_file_name
            ? text('trash-version-file', { file: entry.original_file_name })
            : text('trash-version')}
        </span>
      )}
      {isPhone && <span className={styles.more}>{left(entry)}</span>}
    </div>
  );
  const actions = (entry: TrashEntry) =>
    !isFixed(entry) && (
      <>
        <IconButton
          label={text('trash-restore', { title: titleOf(entry) })}
          icon={<RestoreIcon />}
          isDisabled={isBusy}
          onPress={() => onRestore(entry)}
        />
        <IconButton
          label={text('trash-delete', { title: titleOf(entry) })}
          icon={<TrashIcon />}
          isDisabled={isBusy}
          onPress={() => onDelete(entry)}
        />
      </>
    );
  const columns: ChoiceColumn<TrashEntry>[] = [
    {
      id: 'preview',
      title: text('section-preview'),
      width: 'max-content',
      cell: (entry) => <PreviewControl document={entry} />,
      hasNoTitle: true,
      kind: 'sign',
    },
    { id: 'title', title: text('column-title'), width: 'minmax(0, 1fr)', cell: title, isName: true },
  ];
  if (!isPhone) {
    const deleted = ({ deleted_at }: TrashEntry) => deleted_at && dayOf(deleted_at);
    columns.push({ id: 'deleted', title: text('trash-deleted-at'), width: 'max-content', cell: deleted });
    if (delay !== undefined)
      columns.push({ id: 'left', title: text('trash-left'), width: 'max-content', cell: left });
  }
  columns.push({
    id: 'actions',
    title: text('trash-actions'),
    width: 'max-content',
    cell: actions,
    hasNoTitle: true,
    kind: 'actions',
  });
  return (
    <ChoiceTable
      label={text('title-trash')}
      items={entries}
      columns={columns}
      nameOf={titleOf}
      selection={selection}
      isFixed={isFixed}
      isStacked={isSmall}
    />
  );
}

/** How far a long deletion is. The line below the list says it to a screen reader, once for each portion. */
function Progress({ done, total }: { done: number; total: number }) {
  const { text } = useLanguage();
  return (
    <Message kind="info">
      <ProgressBar
        aria-label={text('trash-progress')}
        value={done}
        maxValue={total}
        valueLabel={text('trash-deleting', { done, total })}
      >
        {({ percentage, valueText }) => (
          <>
            {valueText}
            <div className={styles.bar}>
              <div className={styles.filled} style={{ width: `${percentage ?? 0}%` }} />
            </div>
          </>
        )}
      </ProgressBar>
      <p>{text('trash-progress-help')}</p>
    </Message>
  );
}

function Asking({
  question,
  ...props
}: {
  /** It stays while the dialog goes away. */
  question: Order | undefined;
  isOpen: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const { text } = useLanguage();
  const { action, ids = [], versions = 0, entry } = question ?? {};
  const title = entry && (entry.title || text('untitled', { id: String(entry.root_document ?? entry.id) }));
  const count = ids.length;
  const areVersions = versions === count;
  const reason = () => {
    if (title === undefined)
      return text(areVersions ? 'trash-ask-only-versions' : 'trash-ask-many', { count });
    return versions ? text('trash-ask-version', { title }) : text('trash-ask-one', { title });
  };
  if (action === 'restore') {
    return (
      <RemovalQuestion {...props} title={text('trash-ask-restore')} confirm={text('trash-restore-selected')}>
        <p>{text('trash-ask-restore-all', { count })}</p>
      </RemovalQuestion>
    );
  }
  return (
    <RemovalQuestion {...props} title={text('trash-ask')} confirm={text('trash-confirm')}>
      <p>{reason()}</p>
      {title === undefined && versions > 0 && !areVersions && (
        <p>{text('trash-ask-versions', { versions })}</p>
      )}
      <p>{text('trash-ask-forever')}</p>
    </RemovalQuestion>
  );
}

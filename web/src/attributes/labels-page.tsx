import { useQuery } from '@tanstack/react-query';
import { type ComponentProps, useEffect, useRef, useState } from 'react';
import { Button, Label as FieldLabel, Input, SearchField } from 'react-aria-components';
import { useNavigate, useSearchParams } from 'react-router';
import { RequestError } from '../api/client.ts';
import { pageFrom, withPage } from '../documents/list-address.ts';
import { TagLabel } from '../documents/tag-label.tsx';
import { useKeys } from '../keys/use-keys.ts';
import { notify } from '../notices/store.ts';
import { AttributeTabs } from '../pages/attribute-tabs.tsx';
import { may } from '../pages/table.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { type ChoiceColumn, ChoiceTable } from '../parts/choice-table.tsx';
import fieldStyles from '../parts/fields.module.css';
import { useIsHere } from '../parts/here.ts';
import { CrossIcon, EditIcon, MoreIcon, PeopleIcon, PlusIcon, TrashIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { ListLine } from '../parts/list-line.tsx';
import { Loading } from '../parts/loading.tsx';
import { useMatchingText } from '../parts/matching.ts';
import { useNarrow } from '../parts/media.ts';
import { Action, MenuOf } from '../parts/menu.tsx';
import { EmptyState, Failure, Message, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { insideRow, RowButton, RowLink } from '../parts/row-link.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { useSaveOnTheSide } from '../preferences/save.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import {
  type LabelOrder,
  type LabelOrderField,
  nameFrom,
  nextOrder,
  orderFrom,
  withLabelOrder,
  withName,
} from './address.ts';
import { kinds, type LabelKind, labelsQuery, newTitles, rightTo } from './kinds.ts';
import styles from './labels-page.module.css';
import { alsoGone, type LabelRow, rowsOf } from './rows.ts';
import { useDeletion } from './use-deletion.ts';
import { useLabelSelection } from './use-label-selection.ts';

const titles = {
  tags: 'title-tags',
  correspondents: 'title-correspondents',
  document_types: 'title-document-types',
  storage_paths: 'title-storage-paths',
} as const satisfies Record<LabelKind, string>;

const addresses = {
  tags: '/attributes/tags',
  correspondents: '/attributes/correspondents',
  document_types: '/attributes/documenttypes',
  storage_paths: '/attributes/storagepaths',
} as const satisfies Record<LabelKind, string>;

const loadLabelDialog = async () => (await import('./label-dialog.tsx')).LabelDialog;
const loadManyDialog = async () => (await import('./share-dialog.tsx')).ShareDialog;

const none: LabelRow[] = [];

/** The list of one kind, with everything that a user can do with one entry or with many. */
export function LabelsPage({ kind }: { kind: LabelKind }) {
  const { text } = useLanguage();
  const [address, setAddress] = useSearchParams();
  const navigate = useNavigate();
  const [page, name, order] = [pageFrom(address), nameFrom(address), orderFrom(address, kind)];
  const { [kind]: pageSize } = usePreference('object_list_sizes');
  const question = { name, order, page, pageSize };
  const list = useQuery(labelsQuery(kind, question));
  const { data, error } = list;
  const rows = data ? rowsOf(data.labels) : none;
  const { count = 0, total = 0 } = data ?? {};
  const pages = Math.ceil(count / pageSize);
  const selection = useLabelSelection(kind, { rows, shownAt: list.dataUpdatedAt }, name);
  const failureText = useFailureText();
  const saveOnTheSide = useSaveOnTheSide();

  const isHere = useIsHere(addresses[kind], false);
  const isBeyond = page > 1 && error instanceof RequestError && error.kind === 'missing';
  useEffect(() => {
    if (isBeyond && isHere()) setAddress((current) => withPage(current, 1), { replace: true });
  }, [isBeyond, isHere, setAddress]);
  const goTo = (next: number) => setAddress((current) => withPage(current, next));

  const myself = useMyself();
  const mayAdd = may(myself, rightTo('add', kind));
  const mayChange = may(myself, rightTo('change', kind));
  const mayDelete = may(myself, rightTo('delete', kind));

  const [edited, setEdited] = useState<LabelRow>();
  const [isEditing, setEditing] = useState(false);
  const edit = (row: LabelRow | undefined) => {
    setEdited(row);
    setEditing(true);
  };
  const [isSharing, setSharing] = useState(false);
  const [asked, setAsked] = useState<LabelRow[]>(none);
  const [isAsking, setAsking] = useState(false);
  /** How often the question has changed while it was open. */
  const [changes, setChanges] = useState(0);
  const ask = (chosen: LabelRow[]) => {
    setAsked(chosen);
    setChanges(0);
    setAsking(true);
  };
  const askAgain = (now: LabelRow[]) => {
    if (!isAsking || !isHere()) return false;
    setAsked(now);
    setChanges((before) => before + 1);
    return true;
  };
  const deletion = useDeletion(kind, askAgain, () => {
    setAsking(false);
    selection.clear();
  });

  const [isCounting, setCounting] = useState(false);
  const selectAll = async () => {
    setCounting(true);
    try {
      await selection.selectAll(isHere);
    } catch (failure) {
      notify({ kind: 'alarm', text: failureText(failure) });
    } finally {
      setCounting(false);
    }
  };

  const chosen = selection.rows;
  const isWaiting = list.isPending || list.isPlaceholderData || isBeyond;
  const isBusy = deletion.isPending || isCounting;
  const locked = {
    share: chosen.filter(({ label }) => !label.user_access?.share).length,
    delete: chosen.filter(({ label }) => !label.user_access?.delete).length,
  };

  useKeys(text(titles[kind]), [
    { key: 'Escape', meaning: text('select-nothing'), run: selection.clear },
    { key: 'Mod+Forward', meaning: text('next-page'), run: () => page < pages && goTo(page + 1) },
    { key: 'Mod+Back', meaning: text('previous-page'), run: () => page > 1 && goTo(page - 1) },
  ]);

  const status = () => {
    if (deletion.isPending) return text('labels-deleting');
    if (chosen.length) return text('labels-selected', { selected: chosen.length, count: total });
    return text('label-count', { kind, count: total });
  };
  return (
    <Page
      title={text(titles[kind])}
      actions={
        mayAdd && (
          <ActionButton main onPress={() => edit(undefined)}>
            <PlusIcon />
            {text(newTitles[kind])}
          </ActionButton>
        )
      }
    >
      <AttributeTabs />
      <div className={styles.tools}>
        <NameFilter
          value={name}
          onChange={(next) => setAddress((current) => withName(current, next), { replace: true })}
        />
        <div className={styles.size}>
          <SelectField
            label={text('rows-on-page')}
            value={String(pageSize) as '25'}
            groups={[{ title: '', options: (['25', '50', '100'] as const).map((id) => ({ id, label: id })) }]}
            onChange={async (size) => {
              // The first page comes first. Otherwise the list asks for a page that does not exist anymore.
              if (page > 1) await navigate({ search: withPage(address, 1).toString() }, { flushSync: true });
              saveOnTheSide({ object_list_sizes: { [kind]: Number(size) as 25 } });
            }}
          />
        </div>
      </div>
      {list.isError && !isBeyond && <Failure error={error} onRetry={() => void list.refetch()} />}
      {list.isPending && <Loading />}
      {data && count === 0 && !isWaiting && (
        <EmptyState title={name ? text('labels-no-match', { name }) : text('labels-none', { kind })}>
          <p>{name ? text('labels-no-match-help') : mayAdd ? text('labels-none-help') : null}</p>
        </EmptyState>
      )}
      {count > 0 && (
        <div className={styles.list} aria-busy={isWaiting}>
          {/* biome-ignore lint/a11y/useSemanticElements: a fieldset is for a form */}
          <div role="group" aria-label={text('labels-choose')} className={styles.actions}>
            <ActionButton isDisabled={isBusy} onPress={selectAll}>
              {text('labels-select-all', { count: total })}
            </ActionButton>
            <ActionButton isDisabled={!chosen.length} onPress={selection.clear}>
              {text('labels-clear')}
            </ActionButton>
            {mayChange && (
              <ActionButton
                isDisabled={isBusy || !chosen.length || locked.share > 0}
                onPress={() => setSharing(true)}
              >
                <PeopleIcon />
                {text('labels-share')}
              </ActionButton>
            )}
            {mayDelete && (
              <ActionButton
                isDisabled={isBusy || !chosen.length || locked.delete > 0}
                onPress={() => ask(chosen)}
              >
                <TrashIcon />
                {text('labels-delete')}
              </ActionButton>
            )}
          </div>
          {((mayChange && locked.share > 0) || (mayDelete && locked.delete > 0)) && (
            <Message kind="info">
              {text('labels-locked', { count: Math.max(locked.share, locked.delete) })}
            </Message>
          )}
          <Entries
            kind={kind}
            rows={rows}
            selection={selection.table}
            order={order}
            onOrder={(field) =>
              setAddress((current) => withLabelOrder(current, nextOrder(orderFrom(current, kind), field)))
            }
            isBusy={isBusy}
            onEdit={edit}
            onDelete={(row) => ask([row])}
          />
          <ListLine isBusy={isWaiting} page={page} pages={pages} onPage={goTo}>
            {status()}
          </ListLine>
        </div>
      )}
      <Asking
        kind={kind}
        rows={asked}
        changes={changes}
        isOpen={isAsking}
        isBusy={deletion.isPending}
        onClose={() => setAsking(false)}
        onConfirm={() => deletion.mutate(asked)}
      />
      <LaterDialog
        load={loadLabelDialog}
        kind={kind}
        label={edited?.label}
        isOpen={isEditing}
        onClose={() => setEditing(false)}
      />
      <LaterDialog
        load={loadManyDialog}
        kind={kind}
        rows={chosen}
        isOpen={isSharing}
        onClose={() => setSharing(false)}
      />
    </Page>
  );
}

/** Milliseconds after the last key, until the list follows. */
const patience = 300;

function NameFilter({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const { text } = useLanguage();
  const [typed, setTyped] = useState(value);
  /** What the address has, or will have in a moment. */
  const reported = useRef(value);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  // The way back in the history changes the address too.
  useEffect(() => {
    if (value === reported.current) return;
    reported.current = value;
    setTyped(value);
  }, [value]);
  const report = (next: string) => {
    clearTimeout(timer.current);
    if (next.trim() === reported.current) return;
    reported.current = next.trim();
    onChange(next);
  };
  return (
    <SearchField
      className={`${fieldStyles.field} ${styles.filter}`}
      value={typed}
      onChange={(next) => {
        setTyped(next);
        clearTimeout(timer.current);
        // An empty field shows everything at once, also after Escape.
        if (!next) report(next);
        else timer.current = setTimeout(() => report(next), patience);
      }}
      onSubmit={report}
    >
      <FieldLabel className={fieldStyles.label}>{text('labels-filter')}</FieldLabel>
      <div className={fieldStyles.input}>
        <Input autoComplete="off" />
        {typed && (
          <Button
            className={fieldStyles.inner}
            aria-label={text('empty-field', { field: text('labels-filter') })}
          >
            <CrossIcon />
          </Button>
        )}
      </div>
    </SearchField>
  );
}

function Entries({
  kind,
  rows,
  selection,
  order,
  onOrder,
  isBusy,
  onEdit,
  onDelete,
}: {
  kind: LabelKind;
  rows: LabelRow[];
  selection: ComponentProps<typeof ChoiceTable>['selection'];
  order: LabelOrder | undefined;
  onOrder: (field: LabelOrderField) => void;
  isBusy: boolean;
  onEdit: (row: LabelRow) => void;
  onDelete: (row: LabelRow) => void;
}) {
  const { text } = useLanguage();
  const dates = useFormats();
  const matching = useMatchingText();
  const isPhone = useNarrow('phone');
  const myself = useMyself();
  const [seesDocuments, mayChange, mayDelete] = [
    may(myself, 'view_document'),
    may(myself, rightTo('change', kind)),
    may(myself, rightTo('delete', kind)),
  ];
  const documentsOf = ({ id }: LabelRow) => `/documents?${kinds[kind].filter}=${id}`;

  const name = (row: LabelRow) => {
    const { label, level, above } = row;
    const shown =
      kind === 'tags' ? <TagLabel tag={{ name: label.name, color: label.color ?? '' }} /> : label.name;
    return (
      <div className={styles.name} style={{ paddingInlineStart: `${(level - 1) * 1.25}rem` }}>
        {label.user_access?.change ? (
          <RowButton className={styles.open} dir="auto" onClick={() => onEdit(row)}>
            {shown}
          </RowButton>
        ) : (
          <span className={styles.text} dir="auto">
            {shown}
          </span>
        )}
        {above !== undefined && <span className={styles.unseen}>{text('label-below', { name: above })}</span>}
        {isPhone && (
          <span className={styles.more}>{text('document-count', { count: label.document_count ?? 0 })}</span>
        )}
      </div>
    );
  };
  const count = (row: LabelRow) => {
    const { name, document_count: documents = 0 } = row.label;
    if (!documents || !seesDocuments) return dates.number(documents);
    return (
      <RowLink
        to={documentsOf(row)}
        aria-label={text('label-documents', { name, count: documents })}
        title={text('label-documents', { name, count: documents })}
      >
        {dates.number(documents)}
      </RowLink>
    );
  };
  /** Why the user cannot use a function. Without the right for the whole kind, there is no button at all. */
  const reasons = ({ label: { user_access: access } }: LabelRow) => ({
    change: access?.change ? undefined : text('label-not-changeable'),
    delete: access?.delete ? undefined : text('label-not-deletable'),
  });
  const actions = (row: LabelRow) => {
    const { name } = row.label;
    const reason = reasons(row);
    return (
      <>
        {mayChange && (
          <IconButton
            label={text('label-edit', { name })}
            icon={<EditIcon />}
            reason={reason.change}
            onPress={() => onEdit(row)}
          />
        )}
        {mayDelete && (
          <IconButton
            label={text('label-delete', { name })}
            icon={<TrashIcon />}
            reason={reason.delete}
            isDisabled={isBusy}
            onPress={() => onDelete(row)}
          />
        )}
      </>
    );
  };
  /** All actions of an entry in one menu, for a narrow window. */
  const menu = (row: LabelRow) => {
    const { name, document_count: documents = 0 } = row.label;
    const { change, delete: removal } = reasons(row);
    const hasDocuments = seesDocuments && documents > 0;
    const mayEdit = mayChange && !change;
    const mayRemove = mayDelete && !removal;
    const why = [mayChange && change, mayDelete && removal].filter((reason) => !!reason);
    if (!hasDocuments && !mayEdit && !mayRemove && !why.length) return null;
    return (
      <span {...insideRow}>
        <MenuOf
          aria-label={text('label-actions', { name })}
          button={<IconButton label={text('label-actions', { name })} icon={<MoreIcon />} />}
          before={why.length > 0 && <p className={styles.why}>{why.join(' ')}</p>}
        >
          {mayEdit && (
            <Action icon={<EditIcon />} onAction={() => onEdit(row)}>
              {text('edit')}
            </Action>
          )}
          {mayRemove && !isBusy && (
            <Action icon={<TrashIcon />} onAction={() => onDelete(row)}>
              {text('delete')}
            </Action>
          )}
          {hasDocuments && (
            <Action href={documentsOf(row)}>{text('label-show', { count: documents })}</Action>
          )}
        </MenuOf>
      </span>
    );
  };

  const columns: ChoiceColumn<LabelRow>[] = [
    {
      id: 'name',
      title: text('name'),
      // A long rule must not take the room of the names. A tag on the last level stands 5rem further in.
      width: `minmax(${isPhone ? 0 : kind === 'tags' ? '13rem' : '11rem'}, 1fr)`,
      cell: name,
      isName: true,
      isSortable: true,
    },
  ];
  if (!isPhone) {
    if (kind === 'storage_paths')
      columns.push({
        id: 'path',
        title: text('template'),
        width: 'minmax(8rem, 1.5fr)',
        cell: ({ label: { path } }) => (
          <bdi className={styles.path} dir="ltr" translate="no" title={path}>
            {path}
          </bdi>
        ),
        isSortable: true,
      });
    columns.push(
      {
        id: 'matching_algorithm',
        title: text('matching'),
        width: 'fit-content(20rem)',
        cell: ({ label }) => matching(label),
        isSortable: true,
      },
      {
        id: 'document_count',
        title: text('title-documents'),
        width: 'max-content',
        cell: count,
        isSortable: true,
      },
    );
    if (kind === 'tags')
      columns.push({
        id: 'color',
        title: text('label-color'),
        width: 'max-content',
        cell: ({ label: { color } }) => (
          <span className={styles.color} translate="no">
            <span className={styles.sample} style={{ backgroundColor: color }} />
            {color}
          </span>
        ),
        isSortable: true,
      });
    if (kind === 'correspondents')
      columns.push({
        id: 'last_correspondence',
        title: text('label-last'),
        width: 'max-content',
        cell: ({ label: { last_correspondence: last } }) => (last ? dates.day(last) : '–'),
        isSortable: true,
      });
  }
  columns.push({
    id: 'actions',
    title: text('labels-actions'),
    width: 'max-content',
    cell: isPhone ? menu : actions,
    hasNoTitle: true,
    kind: 'actions',
  });
  return (
    <ChoiceTable
      label={text(titles[kind])}
      items={rows}
      columns={columns}
      nameOf={({ label }) => label.name}
      selection={selection}
      order={{
        column: order?.field,
        descending: order?.descending === true,
        onSort: (column) => onOrder(column as LabelOrderField),
      }}
    />
  );
}

/** The question names the entry or the number, what happens to the documents, and what else goes away. */
function Asking({
  kind,
  rows,
  changes,
  ...props
}: {
  kind: LabelKind;
  rows: LabelRow[];
  changes: number;
  isOpen: boolean;
  isBusy: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  const { text } = useLanguage();
  const [only] = rows;
  const lower = alsoGone(rows).length;
  return (
    <RemovalQuestion
      {...props}
      title={text('labels-ask')}
      confirm={text('delete')}
      change={changes ? { count: changes, text: text('labels-ask-again') } : undefined}
    >
      <p>
        {rows.length === 1 && only
          ? text('labels-ask-one', { kind, name: only.label.name })
          : text('labels-ask-many', { kind, count: rows.length })}
      </p>
      {lower > 0 && <p>{text('labels-ask-below', { count: lower })}</p>}
      <p>{text(kind === 'storage_paths' ? 'paths-ask-documents' : 'labels-ask-documents')}</p>
    </RemovalQuestion>
  );
}

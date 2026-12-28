import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { useSearchParams } from 'react-router';
import { api, body, type CustomField, RequestError } from '../api/client.ts';
import { isAway, requestDetails } from '../api/failure.ts';
import { customFieldsQuery } from '../api/queries.ts';
import { nameFrom, withName } from '../attributes/address.ts';
import labelStyles from '../attributes/labels-page.module.css';
import { typeNames } from '../documents/custom-text.ts';
import { notify } from '../notices/store.ts';
import { AttributeTabs } from '../pages/attribute-tabs.tsx';
import { may } from '../pages/table.ts';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { EditIcon, PlusIcon, TrashIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Loading } from '../parts/loading.tsx';
import { hasWords } from '../parts/match.ts';
import { useNarrow } from '../parts/media.ts';
import { EmptyState, Failure, useFailureText } from '../parts/message.tsx';
import { Page } from '../parts/page.tsx';
import { RemovalQuestion } from '../parts/removal-question.tsx';
import { RowButton, RowLink } from '../parts/row-link.tsx';
import { SearchFilter } from '../parts/search-filter.tsx';
import { Table } from '../parts/table.tsx';
import { useApp, useMyself } from '../start/app.tsx';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { TurnedOff } from '../workflows/turned-off.tsx';
import { withField } from './definition.ts';
import styles from './fields-page.module.css';
import { loadFieldsAgain } from './use-definition.ts';

const loadDialog = async () => (await import('./field-dialog.tsx')).FieldDialog;

/** The documents with this field, also the ones where it is empty. */
const documentsWith = (id: number) =>
  `/documents?${new URLSearchParams({ custom_field_query: withField(id) })}`;

/** All custom fields. They belong to nobody, so everybody with the right can change them. */
export function FieldsPage() {
  const { text } = useLanguage();
  const [address, setAddress] = useSearchParams();
  const name = nameFrom(address);
  const { data, error, refetch } = useQuery({ ...customFieldsQuery, staleTime: 0 });
  const myself = useMyself();
  const [mayAdd, mayChange, mayDelete] = [
    may(myself, 'add_customfield'),
    may(myself, 'change_customfield'),
    may(myself, 'delete_customfield'),
  ];
  const [edited, setEdited] = useState<number>();
  const [isEditing, setEditing] = useState(false);
  const edit = (id: number | undefined) => {
    setEdited(id);
    setEditing(true);
  };
  const [asked, setAsked] = useState<CustomField>();
  const [isAsking, setAsking] = useState(false);

  const all = data && [...data.values()];
  const shown = all?.filter((field) => !name || hasWords(field.name, name)) ?? [];
  return (
    <Page
      title={text('title-custom-fields')}
      actions={
        mayAdd && (
          <ActionButton main onPress={() => edit(undefined)}>
            <PlusIcon />
            {text('new-field')}
          </ActionButton>
        )
      }
    >
      <AttributeTabs />
      {error && <Failure error={error} onRetry={() => void refetch()} />}
      {!data && !error && <Loading />}
      {all && all.length > 0 && (
        <div className={labelStyles.tools}>
          <SearchFilter
            label={text('labels-filter')}
            className={labelStyles.filter}
            value={name}
            onChange={(next) => setAddress((current) => withName(current, next), { replace: true })}
          />
          <p role="status">{text('fields-count', { count: shown.length })}</p>
        </div>
      )}
      {all?.length === 0 && (
        <EmptyState title={text('fields-none')}>
          <p>{text('fields-none-help')}</p>
        </EmptyState>
      )}
      {all && all.length > 0 && !shown.length && (
        <EmptyState title={text('labels-no-match', { name })}>
          <p>{text('labels-no-match-help')}</p>
        </EmptyState>
      )}
      {shown.length > 0 && (
        <Entries
          fields={shown}
          onEdit={mayChange ? ({ id }) => edit(id) : undefined}
          onDelete={
            mayDelete
              ? (field) => {
                  setAsked(field);
                  setAsking(true);
                  // The page can be open for a long time, and the question names the number of documents.
                  void refetch();
                }
              : undefined
          }
        />
      )}
      <LaterDialog load={loadDialog} id={edited} isOpen={isEditing} onClose={() => setEditing(false)} />
      <Deletion
        field={(asked && data?.get(asked.id)) ?? asked}
        isOpen={isAsking}
        onClose={() => setAsking(false)}
      />
    </Page>
  );
}

function Entries({
  fields,
  onEdit,
  onDelete,
}: {
  fields: CustomField[];
  /** Missing without the right. */
  onEdit: ((field: CustomField) => void) | undefined;
  onDelete: ((field: CustomField) => void) | undefined;
}) {
  const { text } = useLanguage();
  const { number } = useFormats();
  const seesDocuments = may(useMyself(), 'view_document');
  const isPhone = useNarrow('phone');
  const count = ({ id, name, document_count: documents = 0 }: CustomField) => {
    if (!documents || !seesDocuments) return number(documents);
    const label = text('label-documents', { name, count: documents });
    return (
      <RowLink to={documentsWith(id)} aria-label={label} title={label}>
        {number(documents)}
      </RowLink>
    );
  };
  const name = (field: CustomField) => (
    <span className={styles.name}>
      {onEdit ? (
        <RowButton className={labelStyles.open} dir="auto" onClick={() => onEdit(field)}>
          {field.name}
        </RowButton>
      ) : (
        <span dir="auto">{field.name}</span>
      )}
      {isPhone && <span className={labelStyles.more}>{text(typeNames[field.data_type])}</span>}
    </span>
  );
  const type = {
    title: text('field-kind'),
    cell: ({ data_type }: CustomField) => text(typeNames[data_type]),
  };
  const actions = {
    title: text('labels-actions'),
    hasNoTitle: true,
    cell: (field: CustomField) => (
      <span className={styles.actions}>
        {/* On a phone, there is only room for one button, and the name does the same. */}
        {onEdit && !isPhone && (
          <IconButton
            label={text('label-edit', { name: field.name })}
            icon={<EditIcon />}
            onPress={() => onEdit(field)}
          />
        )}
        {onDelete && (
          <IconButton
            label={text('label-delete', { name: field.name })}
            icon={<TrashIcon />}
            onPress={() => onDelete(field)}
          />
        )}
      </span>
    ),
  };
  return (
    <Table<CustomField>
      label={text('title-custom-fields')}
      items={fields}
      columns={[
        { title: text('name'), cell: name },
        // A narrow window has the type below the name, so that nobody has to look for the buttons.
        ...(isPhone ? [] : [type]),
        { title: text('title-documents'), cell: count, isNumber: true },
        ...(onEdit || onDelete ? [actions] : []),
      ]}
    />
  );
}

/** The question before a field goes away, and the way to the server. */
function Deletion({
  field,
  isOpen,
  onClose,
}: {
  /** It stays while the dialog goes away. */
  field: CustomField | undefined;
  isOpen: boolean;
  onClose: () => void;
}) {
  const { text } = useLanguage();
  const { language } = useApp();
  const queries = useQueryClient();
  const failureText = useFailureText();
  const myself = useMyself();
  const { id = 0, name = '', document_count: count = 0 } = field ?? {};
  const deletion = useMutation({
    mutationFn: async ({ id }: { id: number; name: string }) => {
      const answer = await api.DELETE('/api/custom_fields/{id}/', { params: { path: { id } } });
      // Somebody else was faster.
      if (answer.response.status !== 404) body(answer);
    },
    onSuccess: (_, { name }) =>
      notify({ kind: 'good', text: language.current().text('label-deleted', { name }) }, { isKept: true }),
    onError: (error) => {
      const { text } = language.current();
      const isUnknown = !(error instanceof RequestError) || isAway(error);
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'labels-delete-open' : 'labels-delete-failed'),
        details: requestDetails(error, failureText(error)),
      });
    },
    onSettled: () => loadFieldsAgain(queries),
  });
  return (
    <RemovalQuestion
      title={text('labels-ask')}
      confirm={text('delete')}
      isOpen={isOpen}
      isBusy={deletion.isPending}
      onClose={onClose}
      onConfirm={() => {
        onClose();
        deletion.mutate({ id, name });
      }}
    >
      <p>{text('fields-ask', { name, count })}</p>
      {!myself.user.is_superuser && <p>{text('fields-ask-hidden')}</p>}
      <p>{text('fields-ask-views')}</p>
      {isOpen && <TurnedOff kind="custom_fields" ids={[id]} />}
    </RemovalQuestion>
  );
}

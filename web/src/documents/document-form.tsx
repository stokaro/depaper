import { useMutation } from '@tanstack/react-query';
import { type FormEvent, type ReactNode, useMemo, useState } from 'react';
import { useHref } from 'react-router';
import { api, body, type Document, type Name } from '../api/client.ts';
import { type LabelKind, newTitles } from '../attributes/kinds.ts';
import { notify } from '../notices/store.ts';
import { may, type Right } from '../pages/table.ts';
import { ActionButton, IconButton, IconLink } from '../parts/button.tsx';
import { type Choice, ChoiceField, isMissing, type Typed } from '../parts/choice-fields.tsx';
import { DateField } from '../parts/date-field.tsx';
import { LongTextField, TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { FilterIcon, NumberIcon, PlusIcon } from '../parts/icons.tsx';
import { LaterDialog } from '../parts/later-dialog.tsx';
import { Failure, Message, useFailureText } from '../parts/message.tsx';
import { TagsField } from '../parts/tags-field.tsx';
import type { Preference, PreferenceValue } from '../preferences/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { customIdOf, isCustomKey } from './custom-fields.ts';
import { CustomFieldsSection } from './custom-fields-section.tsx';
import styles from './document-form.module.css';
import { Line } from './line.tsx';
import type { Names } from './names.ts';
import { MoreTagsGo, TagsUnknown } from './newest-tags.ts';
import { tagNames, tagWords } from './tag-words.ts';
import type { CustomFields, SeenFields } from './use-custom-fields.ts';
import type { DocumentFormState, Fields, OwnFields } from './use-document-form.ts';

type Hidden = PreferenceValue<Extract<Preference, 'document_details.hidden_fields'>>[number];

const loadLabelDialog = async () => (await import('../attributes/label-dialog.tsx')).LabelDialog;

/** The field that gets a new label of each kind. */
const targets = {
  tags: { field: 'tags' },
  correspondents: { field: 'correspondent' },
  document_types: { field: 'document_type' },
  storage_paths: { field: 'storage_path' },
} as const satisfies Record<LabelKind, { field: NameField }>;

const labels = {
  title: 'field-title',
  archive_serial_number: 'field-serial',
  created: 'field-created',
  correspondent: 'field-correspondent',
  document_type: 'field-type',
  storage_path: 'field-path',
  tags: 'field-tags',
  content: 'section-content',
} as const satisfies Record<keyof OwnFields, MessageId>;

const isOwn = (name: string): name is keyof OwnFields => Object.hasOwn(labels, name);

/** The fields where the user picks by typing a name. */
type NameField = 'correspondent' | 'document_type' | 'storage_path' | 'tags';

/** The section of the page that has this field. */
export const sectionOf = (name: keyof Fields) => (name === 'content' ? 'content' : 'details');

/** Leads to all documents with the same value. It opens beside the form, so no entry gets lost. */
function FilterLink({ search, label }: { search: string; label: string }) {
  const href = useHref(`/documents?${search}`);
  return <IconLink label={label} icon={<FilterIcon />} href={href} target="_blank" rel="noreferrer" />;
}

interface FormProps {
  document: Document;
  form: DocumentFormState;
  names: Names;
  /** The custom fields that this user can see. */
  fields: CustomFields;
  /** Also the custom fields that somebody has deleted meanwhile. */
  seenFields: SeenFields;
  mayChange: boolean;
}

/** Fills in the number for the next paper original. The user can still change it, and saves it. */
function NextNumber({ onNumber }: { onNumber: (next: number) => void }) {
  const { text } = useLanguage();
  const failureText = useFailureText();
  const ask = useMutation({
    mutationFn: async () => body(await api.GET('/api/documents/next_asn/')),
    onSuccess: onNumber,
    onError: (error) => notify({ kind: 'alarm', text: failureText(error) }),
  });
  return (
    <IconButton
      label={text('next-serial')}
      icon={<NumberIcon />}
      isDisabled={ask.isPending}
      onPress={() => ask.mutate()}
    />
  );
}

export function DetailsSection({ document, form, names, fields, seenFields, mayChange }: FormProps) {
  const { text } = useLanguage();
  const myself = useMyself();
  const hidden = usePreference('document_details.hidden_fields');
  const [creates, setCreates] = useState<{ kind: LabelKind; name: string }>();
  const { values, reasons, change, typed, type } = form;
  const field = <Name extends keyof OwnFields>(name: Name) => ({
    label: text(labels[name] as 'field-title'),
    value: values[name],
    onChange: (value: Fields[Name]) => change(name, value),
    error: reasons[name],
    isReadOnly: !mayChange,
  });
  const line = (name: keyof OwnFields) => ({ name, form, names });
  const typing = (name: NameField) => ({
    typed: typed[name],
    onTyped: (next: Typed | undefined) => type(name, next),
  });
  const plus = (kind: LabelKind, name: NameField) => (
    <IconButton
      label={text(newTitles[kind])}
      icon={<PlusIcon />}
      onPress={() => setCreates({ kind, name: typed[name]?.text ?? '' })}
    />
  );
  /** The way out of a name that is not in the list. */
  const missing = (kind: LabelKind, name: NameField, items: Choice[] | undefined) => {
    const entry = typed[name];
    if (!isMissing(items, entry)) return undefined;
    const wanted = entry.text.trim();
    return (
      <ActionButton onPress={() => setCreates({ kind, name: wanted })}>
        {text('create-name', { name: wanted })}
      </ActionButton>
    );
  };
  // Nobody can decide about a field that is not there.
  const shows = (name: Hidden, right?: Right) =>
    form.conflicts.includes(name) || (!hidden.includes(name) && (!right || may(myself, right)));

  const choice = (name: 'correspondent' | 'document_type' | 'storage_path', newKind?: LabelKind) => {
    const value = values[name];
    const items = names[name];
    const isPrivate = value !== null && !!items && !items.has(value);
    const known = value === null ? undefined : items?.get(value)?.name;
    const hint = () => {
      if (isPrivate) return text('private-value');
      return name === 'storage_path' && value === null ? text('default-path') : undefined;
    };
    return (
      <Line
        {...line(name)}
        controls={
          <>
            {newKind && mayChange && plus(newKind, name)}
            {known && (
              <FilterLink
                search={`${name}__id__in=${value}`}
                label={text('filter-by-new-tab', { name: known })}
              />
            )}
          </>
        }
        help={newKind && mayChange && missing(newKind, name, sorted(items))}
      >
        <ChoiceField {...field(name)} {...typing(name)} items={sorted(items)} hint={hint()} />
      </Line>
    );
  };

  const tags = names.tag;
  const tagList = useMemo(() => sorted(tags), [tags]);
  const mayCreateTag = mayChange && may(myself, 'add_tag');
  const privateTags = tags ? values.tags.filter((id) => !tags.has(id)).length : 0;
  return (
    <>
      <Line {...line('title')}>
        <TextInputField {...field('title')} />
      </Line>
      {shows('archive_serial_number') && (
        <Line
          {...line('archive_serial_number')}
          controls={mayChange && <NextNumber onNumber={(next) => change('archive_serial_number', next)} />}
        >
          <WholeNumberField {...field('archive_serial_number')} hint={text('field-serial-hint')} />
        </Line>
      )}
      <Line {...line('created')}>
        <DateField {...field('created')} />
      </Line>
      {shows('correspondent', 'view_correspondent') &&
        choice('correspondent', may(myself, 'add_correspondent') ? 'correspondents' : undefined)}
      {shows('document_type', 'view_documenttype') &&
        choice('document_type', may(myself, 'add_documenttype') ? 'document_types' : undefined)}
      {shows('storage_path', 'view_storagepath') &&
        choice('storage_path', may(myself, 'add_storagepath') ? 'storage_paths' : undefined)}
      {shows('tags', 'view_tag') && (
        <Line
          {...line('tags')}
          controls={
            <>
              {mayCreateTag && plus('tags', 'tags')}
              {values.tags.length > privateTags && (
                <FilterLink
                  search={`tags__id__all=${values.tags.filter((id) => tags?.has(id)).join(',')}`}
                  label={text('filter-by-tags-new-tab')}
                />
              )}
            </>
          }
          help={mayCreateTag && missing('tags', 'tags', tagList)}
        >
          <TagsField {...field('tags')} {...typing('tags')} items={tagList} />
        </Line>
      )}
      <CustomFieldsSection
        document={document.id}
        form={form}
        fields={fields}
        seen={seenFields}
        mayChange={mayChange}
      />
      <LaterDialog
        load={loadLabelDialog}
        kind={creates?.kind ?? 'tags'}
        suggested={creates?.name ?? ''}
        isOpen={!!creates}
        onClose={() => setCreates(undefined)}
        onSaved={(id) => {
          if (!creates) return;
          const { field } = targets[creates.kind];
          if (field === 'tags') form.addTag(id);
          else change(field, id);
          type(field, undefined);
        }}
      />
    </>
  );
}

/** The names in the order of the server, or nothing while they load. */
const sorted = <Item extends Name>(
  items: ReadonlyMap<number, Item> | null | undefined,
): Item[] | undefined => (items ? [...items.values()] : undefined);

export function ContentSection({ form, names, mayChange }: Omit<FormProps, 'fields' | 'seenFields'>) {
  const { text } = useLanguage();
  return (
    <Line name="content" form={form} names={names}>
      <LongTextField
        label={text('section-content')}
        value={form.values.content}
        onChange={(value) => form.change('content', value)}
        error={form.reasons.content}
        hint={form.stored.content ? undefined : text('no-content')}
        isReadOnly={!mayChange}
      />
    </Line>
  );
}

/** The buttons for the entries. They stand above the form, or at the end of a small window. */
export function SaveButtons({
  form,
  onNext,
  hasNext,
  isReady,
}: {
  form: DocumentFormState;
  /** Whether it is known what comes next. */
  isReady: boolean;
  /** Goes to the next document, or closes the page after the last one. */
  onNext: () => void;
  hasNext: boolean;
}) {
  const { text } = useLanguage();
  const { isChanged, canSave, isSaving, isSaved, save, discard } = form;
  const isIdle = !canSave || isSaving;
  return (
    <div className={styles.actions}>
      <ActionButton main type="submit" form={formId} isDisabled={isIdle}>
        {text(isSaving ? 'saving' : 'save')}
      </ActionButton>
      <ActionButton isDisabled={isIdle || !isReady} onPress={() => save(onNext)}>
        {text(hasNext ? 'save-next' : 'save-close')}
      </ActionButton>
      <ActionButton isDisabled={!isChanged} onPress={discard}>
        {text('discard')}
      </ActionButton>
      {isSaved && <p className={styles.saved}>{text('saved')}</p>}
    </div>
  );
}

export const formId = 'document-form';

interface MessageProps {
  form: DocumentFormState;
  fields: SeenFields;
  section: string | undefined;
}

/** What the last save did, and what stands in the way of the next one. */
export const SaveMessages = ({ tags, ...props }: MessageProps & { tags: Names['tag'] }) => (
  <>
    <SaveFailure {...props} />
    <DeletedFields {...props} />
    <InboxTags form={props.form} tags={tags} />
    <SavedTags form={props.form} tags={tags} />
  </>
);

/** The settings take the inbox tags away with each save, and nobody thinks of the tags below them. */
function InboxTags({ form: { inboxTags }, tags }: { form: DocumentFormState; tags: Names['tag'] }) {
  const { text } = useLanguage();
  if (!inboxTags) return null;
  const [names, parents] = [inboxTags.tags, inboxTags.parents].map((ids) => tagNames(ids, tags, text));
  return (
    <Message kind="info">
      {text('save-with-inbox', { count: inboxTags.tags.length, tags: names ?? '', parents: parents ?? '' })}
    </Message>
  );
}

/** Custom fields that somebody has deleted while the user was changing them. Everything else can be saved. */
function DeletedFields({ form: { deleted, seek }, fields }: MessageProps) {
  const { text } = useLanguage();
  const [first] = deleted;
  if (!first) return null;
  const names = deleted.map((key) => fields.get(customIdOf(key) ?? 0)?.name ?? text('title-custom-fields'));
  return (
    <Message
      kind="info"
      actions={<ActionButton onPress={() => seek(first)}>{text('show-field')}</ActionButton>}
    >
      {text('fields-deleted', { count: names.length, fields: names.join(', ') })}
    </Message>
  );
}

/** What stands in the way of a save. The entries are still in the fields. */
function SaveFailure({ form, fields, section }: MessageProps) {
  const { text } = useLanguage();
  const labelOf = (name: keyof Fields) =>
    isOwn(name)
      ? text(labels[name] as 'field-title')
      : (fields.get(customIdOf(name) ?? 0)?.name ?? text('title-custom-fields'));
  const listed = (names: (keyof Fields)[]) => names.map(labelOf).join(', ');
  const { error, isUnanswered, conflicts, open, stop, reasons, save, seek } = form;
  const [first] = conflicts;
  const [firstOpen] = open;
  // The message goes away with its button, so the focus goes to the button for the same thing that stays.
  const again = () => {
    document.querySelector<HTMLElement>(`button[type="submit"][form="${formId}"]`)?.focus();
    save();
  };
  if (stop === 'open' && firstOpen) {
    return (
      <Message
        kind="alarm"
        actions={<ActionButton onPress={() => seek(firstOpen)}>{text('show-field')}</ActionButton>}
      >
        {text('open-stops', { fields: listed(open) })}
      </Message>
    );
  }
  // A question that the user can see needs no message, until a save stops at it.
  if (first && (stop || conflicts.some((name) => sectionOf(name) !== section))) {
    const fields = listed(conflicts);
    return (
      <Message
        kind={stop ? 'alarm' : 'info'}
        actions={<ActionButton onPress={() => seek(first)}>{text('show-field')}</ActionButton>}
      >
        {text(stop ? 'conflict-stops' : 'conflict', { fields })}
      </Message>
    );
  }
  if (isUnanswered) {
    return (
      <Message kind="alarm" actions={<ActionButton onPress={again}>{text('try-again')}</ActionButton>}>
        {text('save-unanswered')}
      </Message>
    );
  }
  if (error instanceof TagsUnknown) {
    return (
      <Message kind="alarm" actions={<ActionButton onPress={again}>{text('try-again')}</ActionButton>}>
        {text('save-tags-unknown')}
      </Message>
    );
  }
  // The names stand below it.
  if (error instanceof MoreTagsGo) return <Message kind="alarm">{text('save-more-tags')}</Message>;
  if (!error) return null;
  const names = Object.keys(reasons);
  if (names.length && names.every((name): name is keyof Fields => isOwn(name) || isCustomKey(name))) {
    // The field can be in the other section of the page.
    return <Message kind="alarm">{text('reasons-at-fields', { fields: listed(names) })}</Message>;
  }
  return (
    <Failure error={error} {...(!names.length && { onRetry: again })}>
      <p>{text('entries-kept')}</p>
    </Failure>
  );
}

/** What the server did to the tags with the last save, beyond what the user wanted. */
function SavedTags({ form, tags }: { form: DocumentFormState; tags: Names['tag'] }) {
  const { text } = useLanguage();
  if (!form.tagChanges.length) return null;
  return (
    <Message kind="info">
      {tagWords(form.tagChanges, tags, text).map((words) => (
        <p key={words}>{words}</p>
      ))}
    </Message>
  );
}

/**
 * The element of the form. Enter in a field with one line saves. It stays in the page without its fields, because
 * the button for saving belongs to it.
 */
export function DocumentForm({ form, children }: { form: DocumentFormState; children: ReactNode }) {
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.save();
  };
  return (
    <form id={formId} className={styles.form} onSubmit={submit} hidden={!children} noValidate>
      {children}
    </form>
  );
}

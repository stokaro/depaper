import { type FormEvent, type ReactNode, useState } from 'react';
import { useHref } from 'react-router';
import type { Document, Name } from '../api/client.ts';
import { may, type Right } from '../pages/table.ts';
import { ActionButton, IconButton, IconLink } from '../parts/button.tsx';
import {
  ChoiceField,
  DateField,
  LongTextField,
  TagsField,
  TextInputField,
  WholeNumberField,
} from '../parts/fields.tsx';
import { FilterIcon, PlusIcon } from '../parts/icons.tsx';
import { Failure, Message } from '../parts/message.tsx';
import type { Preference, PreferenceValue } from '../preferences/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { CreateLabel, type NewKind } from './create-label.tsx';
import { useDates } from './dates.ts';
import styles from './document-form.module.css';
import type { Names } from './names.ts';
import type { DocumentFormState, Fields } from './use-document-form.ts';

type Hidden = PreferenceValue<Extract<Preference, 'document_details.hidden_fields'>>[number];

const labels = {
  title: 'field-title',
  archive_serial_number: 'field-serial',
  created: 'field-created',
  correspondent: 'field-correspondent',
  document_type: 'field-type',
  storage_path: 'field-path',
  tags: 'field-tags',
  content: 'section-content',
} as const satisfies Record<keyof Fields, MessageId>;

/** Leads to all documents with the same value. It opens beside the form, so no entry gets lost. */
function FilterLink({ search, label }: { search: string; label: string }) {
  const href = useHref(`/documents?${search}`);
  return <IconLink label={label} icon={<FilterIcon />} href={href} target="_blank" rel="noreferrer" />;
}

interface FormProps {
  document: Document;
  form: DocumentFormState;
  names: Names;
  mayChange: boolean;
}

/** A field with what belongs to it: the controls beside it, and the value that somebody else has saved. */
function Line({
  name,
  form,
  names,
  controls,
  children,
}: Omit<FormProps, 'document' | 'mayChange'> & {
  name: keyof Fields;
  controls?: ReactNode;
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const dates = useDates();
  const { stored, conflicts, change } = form;
  const theirs = () => {
    const value = stored[name];
    if (value === null || value === '') return text('no-value');
    if (name === 'created') return dates.day(String(value));
    if (name === 'correspondent' || name === 'document_type' || name === 'storage_path')
      return names[name]?.get(Number(value))?.name ?? text('private');
    const words = String(value);
    return words.length > 200 ? `${words.slice(0, 200)}…` : words;
  };
  return (
    <div className={`${styles.line} ${name === 'content' ? styles.fill : ''}`}>
      {children}
      {controls && <div className={styles.controls}>{controls}</div>}
      {conflicts.includes(name) && (
        <div className={styles.conflict} role="status">
          <p>{text('conflict-value', { value: theirs() })}</p>
          <ActionButton onPress={() => change(name, stored[name])}>{text('conflict-take')}</ActionButton>
        </div>
      )}
    </div>
  );
}

export function DetailsSection({ form, names, mayChange }: FormProps) {
  const { text } = useLanguage();
  const myself = useMyself();
  const hidden = usePreference('document_details.hidden_fields');
  const [creates, setCreates] = useState<NewKind>();
  const { values, reasons, change } = form;
  const field = <Name extends keyof Fields>(name: Name) => ({
    label: text(labels[name] as 'field-title'),
    value: values[name],
    onChange: (value: Fields[Name]) => change(name, value),
    error: reasons[name],
    isReadOnly: !mayChange,
  });
  const line = (name: keyof Fields) => ({ name, form, names });
  const shows = (name: Hidden, right?: Right) => !hidden.includes(name) && (!right || may(myself, right));

  const choice = (name: 'correspondent' | 'document_type' | 'storage_path', newKind?: NewKind) => {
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
            {newKind && mayChange && (
              <IconButton
                label={text(newKind === 'correspondent' ? 'new-correspondent' : 'new-type')}
                icon={<PlusIcon />}
                onPress={() => setCreates(newKind)}
              />
            )}
            {known && (
              <FilterLink
                search={`${name}__id__in=${value}`}
                label={text('filter-by-new-tab', { name: known })}
              />
            )}
          </>
        }
      >
        <ChoiceField {...field(name)} items={sorted(items)} hint={hint()} />
      </Line>
    );
  };

  const tags = names.tag;
  const privateTags = tags ? values.tags.filter((id) => !tags.has(id)).length : 0;
  return (
    <>
      <Line {...line('title')}>
        <TextInputField {...field('title')} />
      </Line>
      {shows('archive_serial_number') && (
        <Line {...line('archive_serial_number')}>
          <WholeNumberField {...field('archive_serial_number')} hint={text('field-serial-hint')} />
        </Line>
      )}
      <Line {...line('created')}>
        <DateField {...field('created')} />
      </Line>
      {shows('correspondent', 'view_correspondent') &&
        choice('correspondent', may(myself, 'add_correspondent') ? 'correspondent' : undefined)}
      {shows('document_type', 'view_documenttype') &&
        choice('document_type', may(myself, 'add_documenttype') ? 'document_type' : undefined)}
      {shows('storage_path', 'view_storagepath') && choice('storage_path')}
      {shows('tags', 'view_tag') && (
        <Line
          {...line('tags')}
          controls={
            <>
              {mayChange && may(myself, 'add_tag') && (
                <IconButton label={text('new-tag')} icon={<PlusIcon />} onPress={() => setCreates('tag')} />
              )}
              {values.tags.length > privateTags && (
                <FilterLink
                  search={`tags__id__all=${values.tags.filter((id) => tags?.has(id)).join(',')}`}
                  label={text('filter-by-tags-new-tab')}
                />
              )}
            </>
          }
        >
          <TagsField
            {...field('tags')}
            items={sorted(tags)}
            hint={privateTags ? text('private-tags', { count: privateTags }) : undefined}
          />
        </Line>
      )}
      {creates && (
        <CreateLabel
          kind={creates}
          onClose={() => setCreates(undefined)}
          onCreated={(id) => (creates === 'tag' ? change('tags', [...values.tags, id]) : change(creates, id))}
        />
      )}
    </>
  );
}

const sorted = <Item extends Name>(items: ReadonlyMap<number, Item> | null | undefined): Item[] => [
  ...(items?.values() ?? []),
];

export function ContentSection({ form, names, mayChange }: FormProps) {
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
}: {
  form: DocumentFormState;
  /** Goes to the next document, or closes the page after the last one. */
  onNext: () => void;
  hasNext: boolean;
}) {
  const { text } = useLanguage();
  const { isChanged, isSaving, isSaved, save, discard } = form;
  const isIdle = !isChanged || isSaving;
  return (
    <div className={styles.actions}>
      <ActionButton main type="submit" form={formId} isDisabled={isIdle}>
        {text(isSaving ? 'saving' : 'save')}
      </ActionButton>
      <ActionButton isDisabled={isIdle} onPress={() => save(onNext)}>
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

/** What went wrong with the last save. The entries are still in the fields. */
export function SaveFailure({ form }: { form: DocumentFormState }) {
  const { text } = useLanguage();
  const { error, hasConflict, reasons, save } = form;
  if (hasConflict) return <Message kind="alarm">{text('conflict')}</Message>;
  if (!error) return null;
  const names = Object.keys(reasons);
  if (names.length && names.every((name): name is keyof Fields => Object.hasOwn(labels, name))) {
    // The field can be in the other section of the page.
    const fields = names.map((name) => text(labels[name] as 'field-title')).join(', ');
    return <Message kind="alarm">{text('reasons-at-fields', { fields })}</Message>;
  }
  return (
    <Failure error={error} {...(!names.length && { onRetry: () => save() })}>
      <p>{text('entries-kept')}</p>
    </Failure>
  );
}

/** The element of the form. Enter in a field with one line saves. */
export function DocumentForm({ form, children }: { form: DocumentFormState; children: ReactNode }) {
  const submit = (event: FormEvent) => {
    event.preventDefault();
    form.save();
  };
  return (
    <form id={formId} className={styles.form} onSubmit={submit} noValidate>
      {children}
    </form>
  );
}

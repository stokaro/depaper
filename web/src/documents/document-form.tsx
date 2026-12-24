import { useMutation } from '@tanstack/react-query';
import { type FormEvent, type ReactNode, useEffect, useEffectEvent, useId, useRef, useState } from 'react';
import { useHref } from 'react-router';
import { api, body, type Document, type Name } from '../api/client.ts';
import { notify } from '../notices/store.ts';
import { may, type Right } from '../pages/table.ts';
import { ActionButton, IconButton, IconLink } from '../parts/button.tsx';
import { ChoiceField, isMissing, TagsField, type Typed } from '../parts/choice-fields.tsx';
import { DateField } from '../parts/date-field.tsx';
import { LongTextField, TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { FilterIcon, NumberIcon, PlusIcon } from '../parts/icons.tsx';
import { Failure, Message, useFailureText } from '../parts/message.tsx';
import type { Preference, PreferenceValue } from '../preferences/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { useFormats } from '../text/use-formats.ts';
import { CreateLabel, type NewKind } from './create-label.tsx';
import { placeOfDifference } from './difference.ts';
import styles from './document-form.module.css';
import type { Names } from './names.ts';
import type { DocumentFormState, Fields, NameField } from './use-document-form.ts';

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
  mayChange: boolean;
}

/** Where an entry is not complete: the missing part of a date, then its year, then the only input of a field. */
const openParts = ['[data-placeholder]', '[data-type="year"]', 'input'];

/** A field with what belongs to it: the controls beside it, and the value that somebody else has saved. */
function Line({
  name,
  form,
  names,
  controls,
  help,
  children,
}: Omit<FormProps, 'document' | 'mayChange'> & {
  name: keyof Fields;
  controls?: ReactNode;
  /** A way out when the entry is no value. */
  help?: ReactNode;
  children: ReactNode;
}) {
  const { text } = useLanguage();
  const dates = useFormats();
  const { stored, values, conflicts, change, keepOwn, sought, onFound } = form;
  const line = useRef<HTMLDivElement>(null);
  const question = useRef<HTMLFieldSetElement>(null);
  const questionId = useId();
  const isConflict = conflicts.includes(name);
  const isSought = sought === name && (isConflict || form.open.includes(name));
  const show = useEffectEvent(() => {
    const parts = openParts.map((part) => line.current?.querySelector<HTMLElement>(part));
    const target = form.open.includes(name) ? parts.find(Boolean) : question.current;
    target?.scrollIntoView({ block: 'center' });
    target?.focus({ preventScroll: true });
    onFound();
  });
  useEffect(() => {
    if (isSought) show();
  }, [isSought]);
  // The question goes away with the decision. The focus stays at the field.
  const decide = (decision: () => void) => () => {
    line.current?.focus({ preventScroll: true });
    decision();
  };
  const theirs = () => {
    const value = stored[name];
    if (value === null || value === '') return text('no-value');
    if (name === 'created') return dates.day(String(value));
    if (name === 'correspondent' || name === 'document_type' || name === 'storage_path')
      return names[name]?.get(Number(value))?.name ?? text('private');
    return placeOfDifference(String(value), String(values[name] ?? ''));
  };
  return (
    <div ref={line} tabIndex={-1} className={`${styles.line} ${name === 'content' ? styles.fill : ''}`}>
      {children}
      {controls && <div className={styles.controls}>{controls}</div>}
      {help && <div className={styles.help}>{help}</div>}
      {isConflict && (
        // The focus goes to the question and not to an answer, so that Enter decides nothing by accident.
        <fieldset ref={question} tabIndex={-1} className={styles.conflict} aria-labelledby={questionId}>
          {/* No legend: WebKit draws the box from the middle of a legend. */}
          <p id={questionId} role="status">
            {text('conflict-value', { value: theirs() })}
          </p>
          <ActionButton onPress={decide(() => change(name, stored[name]))}>
            {text('conflict-take')}
          </ActionButton>
          <ActionButton onPress={decide(() => keepOwn(name, stored[name]))}>
            {text('conflict-keep')}
          </ActionButton>
        </fieldset>
      )}
    </div>
  );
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

export function DetailsSection({ form, names, mayChange }: FormProps) {
  const { text } = useLanguage();
  const myself = useMyself();
  const hidden = usePreference('document_details.hidden_fields');
  const [creates, setCreates] = useState<{ kind: NewKind; name: string }>();
  const { values, reasons, change, typed, type } = form;
  const field = <Name extends keyof Fields>(name: Name) => ({
    label: text(labels[name] as 'field-title'),
    value: values[name],
    onChange: (value: Fields[Name]) => change(name, value),
    error: reasons[name],
    isReadOnly: !mayChange,
  });
  const line = (name: keyof Fields) => ({ name, form, names });
  const typing = (name: NameField) => ({
    typed: typed[name],
    onTyped: (next: Typed | undefined) => type(name, next),
  });
  const plus = (kind: NewKind, name: NameField, label: MessageId) => (
    <IconButton
      label={text(label as 'new-tag')}
      icon={<PlusIcon />}
      onPress={() => setCreates({ kind, name: typed[name]?.text ?? '' })}
    />
  );
  /** The way out of a name that is not in the list. */
  const missing = (kind: NewKind, name: NameField, items: Name[] | undefined) => {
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
            {newKind &&
              mayChange &&
              plus(newKind, name, newKind === 'correspondent' ? 'new-correspondent' : 'new-type')}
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
        choice('correspondent', may(myself, 'add_correspondent') ? 'correspondent' : undefined)}
      {shows('document_type', 'view_documenttype') &&
        choice('document_type', may(myself, 'add_documenttype') ? 'document_type' : undefined)}
      {shows('storage_path', 'view_storagepath') && choice('storage_path')}
      {shows('tags', 'view_tag') && (
        <Line
          {...line('tags')}
          controls={
            <>
              {mayCreateTag && plus('tag', 'tags', 'new-tag')}
              {values.tags.length > privateTags && (
                <FilterLink
                  search={`tags__id__all=${values.tags.filter((id) => tags?.has(id)).join(',')}`}
                  label={text('filter-by-tags-new-tab')}
                />
              )}
            </>
          }
          help={mayCreateTag && missing('tag', 'tags', sorted(tags))}
        >
          <TagsField
            {...field('tags')}
            {...typing('tags')}
            items={sorted(tags)}
            hint={privateTags ? text('private-tags', { count: privateTags }) : undefined}
          />
        </Line>
      )}
      {creates && (
        <CreateLabel
          kind={creates.kind}
          suggested={creates.name}
          onClose={() => setCreates(undefined)}
          onCreated={(id) => {
            const { kind } = creates;
            if (kind === 'tag') form.addTag(id);
            else change(kind, id);
            type(kind === 'tag' ? 'tags' : kind, undefined);
          }}
        />
      )}
    </>
  );
}

/** The names in the order of the server, or nothing while they load. */
const sorted = <Item extends Name>(
  items: ReadonlyMap<number, Item> | null | undefined,
): Item[] | undefined => (items ? [...items.values()] : undefined);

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
  const { isChanged, isSaving, isSaved, save, discard } = form;
  const isIdle = !isChanged || isSaving;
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

/** What stands in the way of a save. The entries are still in the fields. */
export function SaveFailure({ form, section }: { form: DocumentFormState; section: string | undefined }) {
  const { text } = useLanguage();
  const listed = (names: (keyof Fields)[]) =>
    names.map((name) => text(labels[name] as 'field-title')).join(', ');
  const { error, conflicts, open, stop, reasons, save, seek } = form;
  const [first] = conflicts;
  const [firstOpen] = open;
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
  if (!error) return null;
  const names = Object.keys(reasons);
  if (names.length && names.every((name): name is keyof Fields => Object.hasOwn(labels, name))) {
    // The field can be in the other section of the page.
    return <Message kind="alarm">{text('reasons-at-fields', { fields: listed(names) })}</Message>;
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

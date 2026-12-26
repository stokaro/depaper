import { useQuery } from '@tanstack/react-query';
import { type FormEvent, useEffect, useId, useMemo, useRef, useState } from 'react';
import { RequestError, type Tag } from '../api/client.ts';
import { tagsQuery } from '../api/queries.ts';
import { Unanswered } from '../documents/draft.ts';
import { TagLabel } from '../documents/tag-label.tsx';
import { notify } from '../notices/store.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { ChoiceField } from '../parts/choice-fields.tsx';
import { ColorField } from '../parts/color-field.tsx';
import { CopyId } from '../parts/copy-id.tsx';
import { Dialog } from '../parts/dialog.tsx';
import { TextInputField } from '../parts/fields.tsx';
import { Loading } from '../parts/loading.tsx';
import { type Matching, ruleOf } from '../parts/matching.ts';
import { MatchingFields } from '../parts/matching-fields.tsx';
import { hasMouse } from '../parts/media.ts';
import { Failure, Message, useFailureText } from '../parts/message.tsx';
import { usePeople } from '../parts/people.ts';
import type { Sharing } from '../parts/sharing.ts';
import { SharingFields } from '../parts/sharing-fields.tsx';
import { useTagOptions } from '../parts/tag-options.tsx';
import { possibleParents } from '../parts/tag-tree.ts';
import { isUnclear } from '../parts/unclear.ts';
import { useApp, useMyself } from '../start/app.tsx';
import type { MessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { detailsOf, type LabelKind } from './kinds.ts';
import styles from './label-dialog.module.css';
import { TemplateFields } from './template-fields.tsx';
import { isEmpty, type LabelField, type LabelForm, Stop, useLabelForm } from './use-label-form.ts';

const titles = {
  tags: { create: { title: 'new-tag' }, change: { title: 'edit-tag' } },
  correspondents: { create: { title: 'new-correspondent' }, change: { title: 'edit-correspondent' } },
  document_types: { create: { title: 'new-type' }, change: { title: 'edit-type' } },
  storage_paths: { create: { title: 'new-path' }, change: { title: 'edit-path' } },
} as const satisfies Record<LabelKind, unknown>;

export interface LabelDialogProps {
  kind: LabelKind;
  /** The label to change. Without it, the dialog creates one. */
  label?: { id: number } | undefined;
  /** The name for a new label, for example what the user has typed into a field before. */
  suggested?: string;
  isOpen: boolean;
  onClose: () => void;
  /**
   * Runs after each save, when all fields know the label. Then the dialog closes, if the user has typed nothing
   * more meanwhile. It does not run after "Cancel".
   */
  onSaved?: (id: number) => void;
}

/**
 * Creates or changes a tag, a correspondent, a document type or a storage path. It knows nothing about the page
 * behind it.
 */
export function LabelDialog(props: LabelDialogProps) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

function OpenDialog({ kind, label, suggested = '', onClose, onSaved }: LabelDialogProps) {
  const { text } = useLanguage();
  const formId = useId();
  const { language } = useApp();
  const failureText = useFailureText();
  /** A server can need long for an answer. The user can close the dialog meanwhile, and a notice says the end. */
  const isHere = useRef(false);
  useEffect(() => {
    isHere.current = true;
    return () => {
      isHere.current = false;
    };
  }, []);
  const form = useLabelForm({
    kind,
    id: label?.id,
    suggested,
    onSaved: ({ id, name, isNew, hasMore }) => {
      const { text } = language.current();
      const isOpen = isHere.current;
      // An open dialog says it itself.
      if (!isOpen || !hasMore)
        notify({ kind: 'good', text: text(isNew ? 'label-created' : 'label-saved', { name }) });
      if (!isOpen) return;
      onSaved?.(id);
      if (!hasMore) onClose();
    },
    onFailed: (name, error) => {
      if (isHere.current) return;
      const { text } = language.current();
      const isUnknown =
        error instanceof Unanswered || (error instanceof RequestError && error.kind === 'away');
      const reason = error instanceof Stop ? text('label-conflict') : detailsOf(error) || failureText(error);
      notify({
        kind: 'alarm',
        text: text(isUnknown ? 'label-save-open' : 'label-not-saved', { name }),
        ...(!isUnknown && { details: reason }),
      });
    },
  });
  const { values, isNew, isSaving, reasons, error } = form;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // React sees the dialog inside of the form of the page.
    event.stopPropagation();
    form.save();
  };
  const canSave = !!values && !isEmpty(kind, values) && !isSaving;
  const shownFields = [
    'name',
    'path',
    'color',
    'parent',
    'is_inbox_tag',
    'match',
    'matching_algorithm',
    'owner',
  ];
  const isAtField = Object.keys(reasons).some((field) => shownFields.includes(field));
  return (
    <Dialog
      isForm
      title={text(titles[kind][isNew ? 'create' : 'change'].title)}
      isOpen
      onClose={onClose}
      actions={
        <>
          <ActionButton main type="submit" form={formId} isDisabled={!canSave}>
            {text(isSaving ? 'saving' : isNew ? 'create' : 'save')}
          </ActionButton>
          <ActionButton onPress={onClose}>{text('cancel')}</ActionButton>
        </>
      }
    >
      {values ? (
        <form id={formId} className={styles.form} onSubmit={submit} noValidate>
          <TextInputField
            label={text('name')}
            value={values.name}
            onChange={(name) => form.change({ name })}
            error={reasons.name}
            // On a phone, the focus opens a keyboard over the other fields. A new label needs a name first.
            autoFocus={isNew || hasMouse()}
          />
          {kind === 'tags' && <TagFields form={form} values={values} id={form.id} />}
          {kind === 'storage_paths' && (
            <TemplateFields
              value={values.path}
              onChange={(path) => form.change({ path })}
              error={reasons.path}
              hasDocuments={!isNew}
            />
          )}
          <MatchingFields
            value={values}
            onChange={(field, value) => form.change({ [field]: value } as Partial<Matching>)}
            reasons={reasons}
          />
          {form.mayShare && <Access form={form} values={values} />}
          {form.id !== undefined && <CopyId id={form.id} />}
        </form>
      ) : form.loading.error ? (
        <Failure error={form.loading.error} onRetry={form.loading.again} />
      ) : (
        <Loading />
      )}
      {form.hasMore && <Message kind="info">{text('label-has-more')}</Message>}
      {form.isRefused && <Message kind="alarm">{text('label-incomplete')}</Message>}
      {form.isUnanswered && <Message kind="alarm">{text('save-unanswered')}</Message>}
      {form.conflicts.length > 0 && <Conflicts form={form} />}
      {error && !isAtField && <Failure error={error} />}
    </Dialog>
  );
}

type Values = NonNullable<LabelForm['values']>;

const sortedByName = (tags: readonly Tag[], languages: string[]) =>
  tags.toSorted((one, other) => one.name.localeCompare(other.name, languages));

function TagFields({ form, values, id }: { form: LabelForm; values: Values; id: number | undefined }) {
  const { text, formats } = useLanguage();
  const { data: tags } = useQuery(tagsQuery);
  const items = useMemo(() => tags && sortedByName(possibleParents(tags, id), formats), [tags, id, formats]);
  // The names above a tag count, also of a tag that cannot be the parent itself.
  const { fullName, option } = useTagOptions(useMemo(() => tags && [...tags.values()], [tags]));
  const isPrivate = values.parent !== null && !!tags && !tags.has(values.parent);
  const { color } = values;
  return (
    <>
      <div className={styles.color}>
        <ColorField
          label={text('label-color')}
          value={color}
          onChange={(next) => form.change({ color: next })}
          error={
            form.reasons.color ?? (color === '' && form.isRefused ? text('label-color-missing') : undefined)
          }
          standard="#a6cee3"
        />
        {/* It only shows how the name looks, and the name is in the field above. */}
        <span className={styles.sample} aria-hidden="true">
          {!isUnclear(color) && color && (
            <TagLabel tag={{ name: values.name.trim() || text('label-sample'), color }} />
          )}
        </span>
      </div>
      <ChoiceField<number, Tag>
        label={text('label-parent')}
        value={values.parent}
        onChange={(parent) => form.change({ parent })}
        items={items}
        typed={form.typed.parent}
        onTyped={(next) => form.onTyped('parent', next)}
        fullName={fullName}
        option={option}
        hint={isPrivate ? text('private-value') : text('label-parent-hint')}
        error={form.reasons.parent}
      />
      <CheckField
        label={text('label-inbox')}
        hint={text('label-inbox-hint')}
        value={values.is_inbox_tag}
        onChange={(isOn) => form.change({ is_inbox_tag: isOn })}
        error={form.reasons.is_inbox_tag}
      />
    </>
  );
}

const sharingFields = ['owner', 'view_users', 'view_groups', 'change_users', 'change_groups'] as const;

/** The owner and the shared access. It is folded at first, because few people need it. */
function Access({ form, values }: { form: LabelForm; values: Values }) {
  const { text } = useLanguage();
  const { user } = useMyself();
  const [isUnfolded, setUnfolded] = useState(false);
  // Something in it stops the save, so the user has to see it.
  const isStopped =
    !!form.reasons.owner || (form.isRefused && form.openFields.some((field) => field !== 'parent'));
  const isOpen = isUnfolded || isStopped;
  const people = usePeople(isOpen, [values]);
  const typed = Object.fromEntries(
    sharingFields.flatMap((field) => (form.typed[field] ? [[field, form.typed[field]]] : [])),
  );
  /** The owner comes from the settings, and the user can have forgotten that. */
  const isByChoice = !!form.draft && 'owner' in form.draft.edits;
  const note = () => {
    if (!form.isNew || isByChoice) return undefined;
    if (values.owner === null) return text('new-without-owner');
    if (values.owner === user.id) return undefined;
    return text('new-for-other-owner', { reader: user.is_superuser ? 'administrator' : 'user' });
  };
  const words = note();
  return (
    <>
      <details
        className={styles.access}
        open={isOpen}
        onToggle={({ currentTarget }) => setUnfolded(currentTarget.open)}
      >
        <summary>{text('access')}</summary>
        {isOpen && (
          <SharingFields
            value={values}
            {...(!form.isNew && form.draft && { storedOwner: form.draft.stored.owner })}
            onChange={(field, value) => form.change({ [field]: value } as Partial<Sharing>)}
            typed={typed}
            onTyped={form.onTyped}
            people={people}
            reasons={form.reasons}
          />
        )}
      </details>
      {words && <Message kind="info">{words}</Message>}
    </>
  );
}

const fieldNames: Record<LabelField, MessageId> = {
  name: 'name',
  color: 'label-color',
  parent: 'label-parent',
  is_inbox_tag: 'label-inbox',
  path: 'template',
  matching_algorithm: 'matching',
  match: 'matching-pattern',
  is_insensitive: 'matching-ignore-case',
  owner: 'column-owner',
  view_users: 'access-view',
  view_groups: 'access-view',
  change_users: 'access-change',
  change_groups: 'access-change',
};

/** Somebody else has saved other values for the same fields. The user sees them and decides. */
function Conflicts({ form }: { form: LabelForm }) {
  const { text } = useLanguage();
  const people = usePeople(form.conflicts.includes('owner'), [form.draft?.stored]);
  const { data: tags } = useQuery({ ...tagsQuery, enabled: form.conflicts.includes('parent') });
  const { draft } = form;
  if (!draft) return null;
  const textOf = (field: LabelField): string => {
    const value = draft.stored[field];
    if (typeof value === 'boolean') return text(value ? 'yes' : 'no');
    if (field === 'matching_algorithm') {
      const rule = ruleOf(Number(value));
      return rule ? text(rule.name) : String(value);
    }
    if (field === 'owner') {
      if (value === null) return text('filter-no-owner');
      if (value === people.myself.id) return people.myself.name;
      return people.users?.get(Number(value))?.name ?? text('private');
    }
    if (field === 'parent')
      return value === null ? text('no-value') : (tags?.get(Number(value))?.name ?? text('private'));
    return value ? String(value) : text('no-value');
  };
  return (
    <Message
      kind="alarm"
      actions={
        <>
          <ActionButton onPress={() => form.settle(false)}>{text('conflict-take')}</ActionButton>
          <ActionButton onPress={() => form.settle(true)}>{text('conflict-keep')}</ActionButton>
        </>
      }
    >
      <p>{text('label-conflict')}</p>
      {form.conflicts.map((field) => (
        <p key={field}>
          {text('label-conflict-value', { field: text(fieldNames[field] as 'name'), value: textOf(field) })}
        </p>
      ))}
    </Message>
  );
}

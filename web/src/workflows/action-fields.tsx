import { type ReactNode, useState } from 'react';
import { placeholderHelp } from '../address.ts';
import { IconButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { GrowingTextField, TextInputField } from '../parts/fields.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { CrossIcon } from '../parts/icons.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { Message } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { TagsField } from '../parts/tags-field.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { type EntryForm, ManyNames, OneName, PlainTags, Switch } from './entry-fields.tsx';
import { actionNames } from './words.ts';
import {
  type Action,
  type ActionType,
  actions,
  atAddress,
  type Email,
  type Pair,
  type Webhook,
  withCustomFields,
  wrongPairs,
} from './workflow.ts';
import styles from './workflows.module.css';

/** The fields for values bring a calendar, and few workflows need them. */
const loadValues = async () => (await import('./custom-values.tsx')).CustomValues;

const actionHelp = {
  1: 'workflow-assign-help',
  2: 'workflow-remove-help',
  3: 'workflow-mail-help',
  4: 'workflow-webhook-help',
  5: 'workflow-passwords-help',
  6: 'workflow-trash-help',
  7: 'workflow-ocr-help',
  8: 'workflow-suggestions-help',
} as const satisfies Record<ActionType, PlainMessageId>;

/** What the suggestions of a language model can fill in. The API has these names. */
const suggestionFields = {
  title: 'field-title',
  created: 'field-created',
  correspondent: 'field-correspondent',
  document_type: 'field-type',
  storage_path: 'field-path',
  tags: 'field-tags',
} as const satisfies Record<string, PlainMessageId>;

/** What a workflow does with a document. */
export function ActionFields({
  form,
  offered,
}: {
  form: EntryForm<Action>;
  /** Without the present one, if it does not belong to them any more. */
  offered: readonly ActionType[];
}) {
  const { text } = useLanguage();
  const { value, change, reasons } = form;
  const types = offered.includes(value.type) ? offered : [...offered, value.type].toSorted((a, b) => a - b);
  return (
    <>
      <SelectField
        label={text('workflow-action-type')}
        value={String(value.type)}
        groups={[
          { title: '', options: types.map((id) => ({ id: String(id), label: text(actionNames[id]) })) },
        ]}
        onChange={(next) => change({ type: Number(next) as ActionType })}
        hint={text(actionHelp[value.type])}
        error={reasons.type}
      />
      <FieldsOfType form={form} />
    </>
  );
}

function FieldsOfType({ form }: { form: EntryForm<Action> }): ReactNode {
  switch (form.value.type) {
    case actions.assign:
      return <Assign form={form} />;
    case actions.remove:
      return <Remove form={form} />;
    case actions.mail:
      return <Mail form={form} />;
    case actions.webhook:
      return <Hook form={form} />;
    case actions.passwords:
      return <Passwords form={form} />;
    case actions.suggestions:
      return <Suggestions form={form} />;
    default:
      return null;
  }
}

/** A text with placeholders, and the way to their description. */
function Template({
  label,
  value,
  onChange,
  error,
  hint,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  error: string | undefined;
  hint?: string;
}) {
  const { text } = useLanguage();
  return (
    <div className={styles.template}>
      <GrowingTextField isCode label={label} value={value} onChange={onChange} error={error} hint={hint} />
      <a href={placeholderHelp} target="_blank" rel="noreferrer">
        {text('workflow-placeholders')}
      </a>
    </div>
  );
}

function Assign({ form }: { form: EntryForm<Action> }) {
  const { text } = useLanguage();
  const { value, change, reasons, lists, typed, onTyped } = form;
  const fields = value.assign_custom_fields.flatMap((id) => lists.fields?.get(id) ?? []);
  return (
    <>
      <Template
        label={text('field-title')}
        value={value.assign_title}
        onChange={(assign_title) => change({ assign_title })}
        hint={text('workflow-title-hint', { example: '{{ created_year }} {{ correspondent }}' })}
        error={reasons.assign_title}
      />
      <OneName<Action>
        form={form}
        name="assign_correspondent"
        label={text('field-correspondent')}
        items={lists.correspondents}
      />
      <OneName<Action>
        form={form}
        name="assign_document_type"
        label={text('field-type')}
        items={lists.types}
      />
      <OneName<Action>
        form={form}
        name="assign_storage_path"
        label={text('field-path')}
        items={lists.paths}
      />
      <TagsField
        label={text('field-tags')}
        value={value.assign_tags}
        onChange={(assign_tags) => change({ assign_tags })}
        error={reasons.assign_tags}
        items={lists.tags === null ? [] : lists.tags && [...lists.tags.values()]}
        typed={typed.assign_tags}
        onTyped={(next) => onTyped('assign_tags', next)}
      />
      <ManyNames<Action>
        form={{
          ...form,
          change: ({ assign_custom_fields: ids }) => {
            if (!ids) return;
            for (const id of value.assign_custom_fields) {
              if (!ids.includes(id)) {
                onTyped(`value:${id}`, undefined);
                onTyped(`name:${id}`, undefined);
              }
            }
            change(withCustomFields(value, ids));
          },
        }}
        name="assign_custom_fields"
        label={text('title-custom-fields')}
        items={lists.fields}
      />
      {fields.length > 0 && <LaterPart load={loadValues} form={form} fields={fields} />}
      <fieldset className={styles.values}>
        <legend>{text('workflow-people')}</legend>
        <OneName<Action>
          form={form}
          name="assign_owner"
          label={text('column-owner')}
          items={lists.users}
          hint={text('workflow-owner-hint')}
        />
        <People form={form} way="assign_view" />
        <People form={form} way="assign_change" />
      </fieldset>
    </>
  );
}

function People({
  form,
  way,
}: {
  form: EntryForm<Action>;
  way: 'assign_view' | 'assign_change' | 'remove_view' | 'remove_change';
}) {
  const { text } = useLanguage();
  const isView = way.endsWith('view');
  return (
    <>
      <ManyNames<Action>
        form={form}
        name={`${way}_users`}
        label={text(isView ? 'workflow-view-users' : 'workflow-change-users')}
        items={form.lists.users}
      />
      <ManyNames<Action>
        form={form}
        name={`${way}_groups`}
        label={text(isView ? 'workflow-view-groups' : 'workflow-change-groups')}
        items={form.lists.groups}
      />
    </>
  );
}

const removals = [
  { all: 'remove_all_tags', list: 'remove_tags', name: 'title-tags', items: 'tags' },
  {
    all: 'remove_all_correspondents',
    list: 'remove_correspondents',
    name: 'title-correspondents',
    items: 'correspondents',
  },
  {
    all: 'remove_all_document_types',
    list: 'remove_document_types',
    name: 'title-document-types',
    items: 'types',
  },
  {
    all: 'remove_all_storage_paths',
    list: 'remove_storage_paths',
    name: 'title-storage-paths',
    items: 'paths',
  },
  {
    all: 'remove_all_custom_fields',
    list: 'remove_custom_fields',
    name: 'title-custom-fields',
    items: 'fields',
  },
  { all: 'remove_all_owners', list: 'remove_owners', name: 'workflow-owners', items: 'users' },
] as const;

type Extent = 'none' | 'some' | 'all';

/** Nothing, some of a kind, or all of it. */
function ExtentField({
  label,
  value,
  onChange,
  hint,
}: {
  label: string;
  value: Extent;
  onChange: (value: Extent) => void;
  hint?: string | undefined;
}) {
  const { text } = useLanguage();
  return (
    <SelectField<Extent>
      label={label}
      value={value}
      groups={[
        {
          title: '',
          options: [
            { id: 'none', label: text('workflow-keep') },
            { id: 'some', label: text('workflow-remove-some') },
            { id: 'all', label: text('workflow-remove-all') },
          ],
        },
      ]}
      onChange={onChange}
      hint={hint}
    />
  );
}

const accessLists = [
  'remove_view_users',
  'remove_view_groups',
  'remove_change_users',
  'remove_change_groups',
] as const;

function Remove({ form }: { form: EntryForm<Action> }) {
  const { text } = useLanguage();
  const { value, change, lists } = form;
  /** The user wants to choose some of these kinds, and has not chosen any yet. */
  const [opened, setOpened] = useState<ReadonlySet<string>>(new Set());
  const extentOf = (all: boolean, names: readonly (keyof Action)[]): Extent => {
    if (all) return 'all';
    const hasSome = names.some((name) => (value[name] as readonly number[]).length > 0 || opened.has(name));
    return hasSome ? 'some' : 'none';
  };
  /** The lists beside "all" have no effect. They stay, for the way back. */
  const set = (all: keyof Action, names: readonly (keyof Action)[], next: Extent) => {
    setOpened((present) => {
      const others = [...present].filter((name) => !names.includes(name as keyof Action));
      return new Set(next === 'some' ? [...others, ...names] : others);
    });
    for (const name of names) form.onTyped(name, undefined);
    change({
      [all]: next === 'all',
      ...(next === 'none' && Object.fromEntries(names.map((name) => [name, []]))),
    });
  };
  const access = extentOf(value.remove_all_permissions, accessLists);
  return (
    <>
      {removals.map(({ all, list, name, items }) => {
        const extent = extentOf(value[all], [list]);
        const chosen = { form, name: list, label: text('workflow-chosen', { kind: text(name) }) } as const;
        return (
          <div key={all} className={styles.kind}>
            <ExtentField label={text(name)} value={extent} onChange={(next) => set(all, [list], next)} />
            {extent === 'some' && (
              <div className={styles.within}>
                {items === 'tags' ? (
                  <PlainTags<Action>
                    {...chosen}
                    hint={text('workflow-remove-tags-hint')}
                    items={lists.tags}
                  />
                ) : (
                  <ManyNames<Action> {...chosen} items={lists[items]} />
                )}
              </div>
            )}
            {all === 'remove_all_owners' && extent !== 'none' && (
              <Message kind="alarm">{text('workflow-remove-owner-warning')}</Message>
            )}
          </div>
        );
      })}
      <div className={styles.kind}>
        <ExtentField
          label={text('workflow-access')}
          value={access}
          onChange={(next) => set('remove_all_permissions', accessLists, next)}
          hint={access === 'all' ? text('workflow-all-permissions-hint') : undefined}
        />
        {access === 'some' && (
          <div className={styles.within}>
            <People form={form} way="remove_view" />
            <People form={form} way="remove_change" />
          </div>
        )}
      </div>
    </>
  );
}

function Mail({ form }: { form: EntryForm<Action> }) {
  const { text } = useLanguage();
  const { value, reasons } = form;
  const change = (next: Partial<Email>) => form.change({ email: { ...value.email, ...next } });
  return (
    <>
      <TextInputField
        label={text('workflow-mail-to')}
        value={value.email.to}
        onChange={(to) => change({ to })}
        hint={text('workflow-mail-to-hint')}
        error={reasons.to}
      />
      <Template
        label={text('mail-subject')}
        value={value.email.subject}
        onChange={(subject) => change({ subject })}
        error={reasons.subject}
      />
      <Template
        label={text('workflow-mail-body')}
        value={value.email.body}
        onChange={(body) => change({ body })}
        error={reasons.body}
      />
      <CheckField
        label={text('workflow-attach')}
        value={value.email.include_document}
        onChange={(include_document) => change({ include_document })}
      />
    </>
  );
}

function Hook({ form }: { form: EntryForm<Action> }) {
  const { text } = useLanguage();
  const { value, reasons } = form;
  const { webhook } = value;
  const change = (next: Partial<Webhook>) => form.change({ webhook: { ...webhook, ...next } });
  return (
    <>
      <TextInputField
        label={text('workflow-url')}
        value={webhook.url}
        onChange={(url) => form.change({ webhook: atAddress(webhook, url) })}
        hint={text('workflow-url-hint')}
        error={reasons.url}
      />
      <CheckField
        label={text('workflow-use-params')}
        value={webhook.use_params}
        onChange={(use_params) => change({ use_params })}
      />
      {webhook.use_params ? (
        <Pairs
          title={text('workflow-params')}
          hint={text('workflow-params-hint')}
          pairs={webhook.params}
          onChange={(params) => change({ params })}
          ignoresCase={false}
          error={reasons.params}
        />
      ) : (
        <Template
          label={text('workflow-hook-body')}
          value={webhook.body}
          onChange={(body) => change({ body })}
          error={reasons.body}
        />
      )}
      <CheckField
        label={text('workflow-as-json')}
        value={webhook.as_json}
        onChange={(as_json) => change({ as_json })}
      />
      <Pairs
        title={text('workflow-headers')}
        hint={text('workflow-headers-hint')}
        pairs={webhook.headers}
        onChange={(headers) => change({ headers })}
        ignoresCase
        error={reasons.headers}
      />
      <CheckField
        label={text('workflow-attach')}
        value={webhook.include_document}
        onChange={(include_document) => change({ include_document })}
      />
      {webhook.include_document && (
        <Message kind={webhook.use_params ? 'info' : 'alarm'}>
          {text(webhook.use_params ? 'workflow-hook-form' : 'workflow-hook-text-only')}
        </Message>
      )}
    </>
  );
}

/** Names with their values. There is always an empty line at the end for the next one. */
function Pairs({
  title,
  hint,
  pairs,
  onChange,
  ignoresCase,
  error,
}: {
  title: string;
  hint: string;
  pairs: readonly Pair[];
  onChange: (pairs: readonly Pair[]) => void;
  /** Names of headers are the same with small and large letters. */
  ignoresCase: boolean;
  error: string | undefined;
}) {
  const { text } = useLanguage();
  const { ref, ...stays } = useFocusStays();
  const last = pairs.at(-1);
  const lines = !last || last.name || last.value ? [...pairs, { name: '', value: '' }] : pairs;
  const wrong = wrongPairs(lines, ignoresCase);
  const change = (index: number, next: Partial<Pair>) =>
    onChange(lines.map((line, place) => (place === index ? { ...line, ...next } : line)));
  return (
    <fieldset className={styles.values}>
      <legend>{title}</legend>
      <p className={styles.note}>{hint}</p>
      <ul
        ref={(list) => {
          ref.current = list;
        }}
        {...stays}
        className={styles.pairs}
      >
        {lines.map((line, index) => {
          const problem = wrong.get(index);
          const number = index + 1;
          return (
            // biome-ignore lint/suspicious/noArrayIndexKey: the lines have no other name, and only one of them changes
            <li key={index}>
              <TextInputField
                label={text('pair-name', { number })}
                value={line.name}
                onChange={(name) => change(index, { name })}
                error={
                  problem && problem !== 'value'
                    ? text(problem === 'double' ? 'pair-double' : 'pair-missing')
                    : undefined
                }
              />
              <TextInputField
                label={text('pair-value', { number })}
                value={line.value}
                onChange={(value) => change(index, { value })}
                error={problem === 'value' ? text('workflow-header-again') : undefined}
              />
              {index < pairs.length && (line.name || line.value) && (
                <IconButton
                  label={text('pair-remove', { number })}
                  icon={<CrossIcon />}
                  onPress={() => onChange(pairs.filter((_, place) => place !== index))}
                />
              )}
            </li>
          );
        })}
      </ul>
      {error && !wrong.size && <Message kind="alarm">{error}</Message>}
    </fieldset>
  );
}

function Passwords({ form }: { form: EntryForm<Action> }) {
  const { text } = useLanguage();
  const { value, change, reasons } = form;
  return (
    <>
      <GrowingTextField
        isCode
        label={text('workflow-password-list')}
        value={value.passwords}
        onChange={(passwords) => change({ passwords })}
        hint={text('workflow-password-list-hint')}
        error={reasons.passwords}
      />
      <Message kind="info">{text('workflow-passwords-note')}</Message>
    </>
  );
}

function Suggestions({ form }: { form: EntryForm<Action> }) {
  const { text } = useLanguage();
  const { value, change, reasons } = form;
  const chosen = value.ai_suggestion_fields;
  return (
    <>
      <fieldset className={styles.boxes}>
        <legend>{text('workflow-suggested')}</legend>
        {Object.entries(suggestionFields).map(([name, label]) => (
          <CheckField
            key={name}
            label={text(label)}
            value={chosen.includes(name)}
            onChange={(isOn) =>
              change({
                ai_suggestion_fields: isOn ? [...chosen, name] : chosen.filter((one) => one !== name),
              })
            }
          />
        ))}
      </fieldset>
      {reasons.ai_suggestion_fields && <Message kind="alarm">{reasons.ai_suggestion_fields}</Message>}
      <Switch<Action> form={form} name="ai_create_missing" label={text('workflow-create-missing')} />
      <Switch<Action> form={form} name="ai_overwrite_existing" label={text('workflow-overwrite')} />
    </>
  );
}

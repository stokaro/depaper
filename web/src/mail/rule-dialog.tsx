import { useQuery } from '@tanstack/react-query';
import { type ReactNode, useId, useState } from 'react';
import formStyles from '../accounts/account-dialog.module.css';
import { AccountDialogFrame, useNotices } from '../accounts/dialog-frame.tsx';
import { type RecordKind, useRecordForm } from '../accounts/use-record-form.ts';
import type { Name, Tag } from '../api/client.ts';
import { correspondentsQuery, documentTypesQuery, tagsQuery } from '../api/queries.ts';
import { may } from '../pages/table.ts';
import { CheckField } from '../parts/check-field.tsx';
import { ChoiceField, type Typed } from '../parts/choice-fields.tsx';
import { TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { hasMouse } from '../parts/media.ts';
import { Message } from '../parts/message.tsx';
import { SelectField } from '../parts/select-field.tsx';
import { TagsField } from '../parts/tags-field.tsx';
import { useMyself } from '../start/app.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './mail.module.css';
import {
  changeMailRule,
  createMailRule,
  loadMailAgain,
  type MailRule,
  mailAccountsQuery,
  readMailRule,
} from './requests.ts';
import {
  type AttachmentType,
  actions,
  type CorrespondentFrom,
  correspondents,
  emptyingOf,
  firstRule,
  hasTarget,
  type MailAction,
  type MissingField,
  missingIn,
  type PdfLayout,
  type RuleFields,
  ruleChange,
  ruleFieldsOf,
  type Scope,
  scopes,
  type TitleFrom,
  takesFiles,
  takesMail,
} from './rule.ts';
import { actionNames, emptyingWords } from './words.ts';

/** A copy begins with the entries of another rule. */
const kindFrom = (first: RuleFields): RecordKind<RuleFields, MailRule> => ({
  name: 'mail-rule',
  first,
  read: readMailRule,
  fieldsOf: ruleFieldsOf,
  create: ({ name, account, ...rule }) =>
    createMailRule({ ...ruleChange(rule, { ...rule, name, account }), name, account: account ?? 0 }),
  change: (id, changes, fields) => changeMailRule(id, ruleChange(changes, fields)),
  texts: ['name', 'folder'],
  loadAgain: loadMailAgain,
  // Two harmless changes can make a rule together that deletes every mail.
  needsLook: (entered, now) => emptyingOf(now) !== 'nothing' && emptyingOf(now) !== emptyingOf(entered),
});

const fieldNames = {
  name: 'name',
  account: 'mail-account',
  enabled: 'mail-rule-on',
  order: 'mail-order',
  stop_processing: 'mail-stop',
  folder: 'mail-folder',
  maximum_age: 'mail-age',
  filter_from: 'mail-from',
  filter_to: 'mail-to',
  filter_subject: 'mail-subject',
  filter_body: 'mail-text',
  consumption_scope: 'mail-scope',
  attachment_type: 'mail-files',
  pdf_layout: 'mail-layout',
  filter_attachment_filename_include: 'mail-names-in',
  filter_attachment_filename_exclude: 'mail-names-out',
  action: 'mail-action',
  action_parameter: 'mail-target',
  assign_title_from: 'field-title',
  assign_tags: 'field-tags',
  assign_document_type: 'field-type',
  assign_correspondent_from: 'field-correspondent',
  assign_correspondent: 'mail-fixed-correspondent',
  assign_owner_from_rule: 'mail-owner',
} as const satisfies Record<keyof RuleFields, PlainMessageId>;

const scopeNames = {
  1: 'mail-scope-files',
  2: 'mail-scope-mail',
  3: 'mail-scope-both',
} as const satisfies Record<Scope, PlainMessageId>;
const attachmentNames = {
  1: 'mail-files-attached',
  2: 'mail-files-all',
} as const satisfies Record<AttachmentType, PlainMessageId>;
const layoutNames = {
  0: 'mail-layout-usual',
  1: 'mail-layout-text-html',
  2: 'mail-layout-html-text',
  3: 'mail-layout-html',
  4: 'mail-layout-text',
} as const satisfies Record<PdfLayout, PlainMessageId>;
const titleNames = {
  1: 'mail-title-subject',
  2: 'mail-title-file',
  3: 'mail-title-none',
} as const satisfies Record<TitleFrom, PlainMessageId>;
const correspondentNames = {
  1: 'mail-correspondent-none',
  2: 'mail-correspondent-address',
  3: 'mail-correspondent-name',
  4: 'mail-correspondent-fixed',
} as const satisfies Record<CorrespondentFrom, PlainMessageId>;

/** What a rule does not take, because of its action. Many people read a mail on the phone first. */
const actionNotes = {
  2: 'mail-move-note',
  3: 'mail-read-note',
  4: 'mail-flag-note',
  5: 'mail-keyword-note',
} as const satisfies Partial<Record<MailAction, PlainMessageId>>;

const missingTexts = {
  account: 'mail-account-missing',
  order: 'mail-order-missing',
  maximum_age: 'mail-age-missing',
  action_parameter: 'mail-target-missing',
  assign_correspondent: 'mail-correspondent-missing',
} as const satisfies Record<MissingField, PlainMessageId>;

interface Props {
  /** Without it, the dialog creates one. */
  id?: number | undefined;
  /** The entries of a new rule. */
  first?: RuleFields | undefined;
  isOpen: boolean;
  onClose: () => void;
}

/** Creates or changes a mail rule. */
export function MailRuleDialog(props: Props) {
  // Each opening begins from new.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

type NameField = 'account' | 'assign_tags' | 'assign_document_type' | 'assign_correspondent';

function OpenDialog({ id, first = firstRule, onClose }: Props) {
  const { text } = useLanguage();
  const myself = useMyself();
  const notices = useNotices(onClose);
  const [kind] = useState(() => kindFrom(first));
  const form = useRecordForm({
    kind,
    id,
    onSaved: ({ fields, isNew }) => notices.saved(fields.name, isNew),
    onFailed: ({ name }, error) => notices.failed(name, error),
  });
  const { values, isNew, reasons, draft } = form;
  const accounts = useQuery(mailAccountsQuery);
  const [seesTags, seesTypes, seesCorrespondents] = [
    may(myself, 'view_tag'),
    may(myself, 'view_documenttype'),
    may(myself, 'view_correspondent'),
  ];
  const tags = useQuery({ ...tagsQuery, enabled: seesTags });
  const types = useQuery({ ...documentTypesQuery, enabled: seesTypes });
  const correspondentNamesQuery = useQuery({ ...correspondentsQuery, enabled: seesCorrespondents });
  const [typed, setTyped] = useState<{ [Field in NameField]?: Typed }>({});
  const [refusal, setRefusal] = useState<object>();

  const missing = values ? missingIn(values) : [];
  const isIncomplete = missing.length > 0 || Object.keys(typed).length > 0;
  /** Only after the first try, because an empty form is no mistake yet. */
  const needed = (name: MissingField) =>
    refusal && missing.includes(name) ? text(missingTexts[name]) : reasons[name];

  const field = <FieldName extends keyof RuleFields>(name: FieldName, now: RuleFields) => ({
    label: text(fieldNames[name] as 'name'),
    value: now[name],
    onChange: (value: RuleFields[FieldName]) => form.change(name, value),
    error: reasons[name],
  });
  const typing = (name: NameField) => ({
    typed: typed[name],
    onTyped: (next: Typed | undefined) =>
      setTyped(({ [name]: _before, ...others }) => (next ? { ...others, [name]: next } : others)),
  });
  /** A field with a fixed number of choices. The API has a number for each of them. */
  const choice = <
    FieldName extends
      | 'consumption_scope'
      | 'attachment_type'
      | 'pdf_layout'
      | 'action'
      | 'assign_title_from'
      | 'assign_correspondent_from',
  >(
    name: FieldName,
    now: RuleFields,
    names: Record<RuleFields[FieldName], PlainMessageId>,
    more: { hint?: string | undefined } = {},
  ) => (
    <SelectField
      {...more}
      label={text(fieldNames[name] as 'name')}
      value={String(now[name])}
      groups={[
        {
          title: '',
          options: Object.entries<PlainMessageId>(names).map(([id, label]) => ({ id, label: text(label) })),
        },
      ]}
      onChange={(next) => form.change(name, Number(next) as RuleFields[FieldName])}
      error={reasons[name]}
    />
  );

  /** An account that this user may not change cannot get a new rule. The present one stays. */
  const usable = accounts.data?.filter(
    (account) => account.user_access?.change || account.id === draft?.stored.account,
  );
  const hasPrivateAccount =
    !!values?.account && !!accounts.data && !accounts.data.some(({ id }) => id === values.account);
  const textOf = (name: keyof RuleFields): string => {
    const value = draft?.stored[name];
    if (typeof value === 'boolean') return text(value ? 'yes' : 'no');
    const names: Partial<Record<keyof RuleFields, Record<number, PlainMessageId>>> = {
      consumption_scope: scopeNames,
      attachment_type: attachmentNames,
      pdf_layout: layoutNames,
      action: actionNames,
      assign_title_from: titleNames,
      assign_correspondent_from: correspondentNames,
    };
    const word = names[name]?.[Number(value)];
    if (word) return text(word);
    const lists: Partial<Record<keyof RuleFields, ReadonlyMap<number, Name> | undefined>> = {
      account: new Map(accounts.data?.map((account) => [account.id, account])),
      assign_document_type: types.data,
      assign_correspondent: correspondentNamesQuery.data,
      assign_tags: tags.data,
    };
    const items = lists[name];
    if (items && Array.isArray(value))
      return value.map((one) => items.get(one)?.name ?? text('private')).join(', ') || text('no-value');
    if (items && typeof value === 'number') return items.get(value)?.name ?? text('private');
    return value === null || value === '' || value === undefined ? text('no-value') : String(value);
  };

  return (
    <AccountDialogFrame
      title={isNew ? text('new-mail-rule') : text('edit-mail-rule')}
      form={form}
      isEmpty={!values?.name.trim()}
      fields={Object.keys(fieldNames)}
      isIncomplete={isIncomplete}
      refusal={refusal}
      onSubmit={() => {
        setRefusal(isIncomplete ? {} : undefined);
        if (!isIncomplete) form.save();
      }}
      onClose={onClose}
      note={values?.enabled ? emptyingWords(text, values) : undefined}
      isNoteAlarm={values?.action === actions.delete}
      conflicts={form.conflicts.map((name) => ({ field: text(fieldNames[name]), value: textOf(name) }))}
    >
      {values && (
        <>
          <TextInputField {...field('name', values)} autoFocus={isNew || hasMouse()} />
          <ChoiceField
            {...field('account', values)}
            {...typing('account')}
            items={usable}
            hint={hasPrivateAccount ? text('private-value') : undefined}
            error={needed('account')}
          />
          <CheckField {...field('enabled', values)} />

          <Part title={text('mail-part-which')} hint={text('mail-part-which-hint')}>
            <div className={formStyles.pair}>
              <TextInputField {...field('folder', values)} />
              <WholeNumberField
                {...field('maximum_age', values)}
                hint={text('mail-age-hint')}
                error={needed('maximum_age')}
              />
            </div>
            <div className={formStyles.pair}>
              <TextInputField {...field('filter_from', values)} />
              <TextInputField {...field('filter_to', values)} />
            </div>
            <TextInputField {...field('filter_subject', values)} />
            <TextInputField {...field('filter_body', values)} />
          </Part>

          <Part title={text('mail-part-what')}>
            {choice('consumption_scope', values, scopeNames)}
            {takesFiles(values.consumption_scope) && (
              <>
                {choice('attachment_type', values, attachmentNames)}
                <TextInputField
                  {...field('filter_attachment_filename_include', values)}
                  hint={text('mail-names-hint')}
                />
                <TextInputField {...field('filter_attachment_filename_exclude', values)} />
              </>
            )}
            {takesMail(values.consumption_scope) && choice('pdf_layout', values, layoutNames)}
          </Part>

          <Part title={text('mail-part-then')}>
            {choice('action', values, actionNames)}
            {hasTarget(values.action) && (
              <TextInputField
                {...field('action_parameter', values)}
                label={text(values.action === actions.move ? 'mail-target-folder' : 'mail-target-keyword')}
                error={needed('action_parameter')}
              />
            )}
            <Message kind={values.action === actions.delete ? 'alarm' : 'info'}>
              {values.action === actions.delete
                ? text(values.consumption_scope === scopes.files ? 'mail-delete-files' : 'mail-delete-mail')
                : text(actionNotes[values.action])}
            </Message>
          </Part>

          <Part title={text('mail-part-document')}>
            {choice('assign_title_from', values, titleNames)}
            {choice('assign_correspondent_from', values, correspondentNames, {
              hint:
                values.assign_correspondent_from === correspondents.address ||
                values.assign_correspondent_from === correspondents.name
                  ? text('mail-correspondent-hint')
                  : undefined,
            })}
            {values.assign_correspondent_from === correspondents.fixed && (
              <ChoiceField<number, Name>
                {...field('assign_correspondent', values)}
                {...typing('assign_correspondent')}
                items={listOf(correspondentNamesQuery.data, seesCorrespondents)}
                error={needed('assign_correspondent')}
                hint={privateHint(correspondentNamesQuery.data, values.assign_correspondent)}
              />
            )}
            <ChoiceField<number, Name>
              {...field('assign_document_type', values)}
              {...typing('assign_document_type')}
              items={listOf(types.data, seesTypes)}
              hint={privateHint(types.data, values.assign_document_type)}
            />
            <TagsField
              {...field('assign_tags', values)}
              {...typing('assign_tags')}
              items={listOf<Tag>(tags.data, seesTags)}
            />
            <CheckField {...field('assign_owner_from_rule', values)} hint={text('mail-owner-hint')} />
          </Part>

          <Part title={text('mail-part-order')}>
            <WholeNumberField
              {...field('order', values)}
              hint={text('mail-order-hint')}
              error={needed('order')}
            />
            <CheckField {...field('stop_processing', values)} hint={text('mail-stop-hint')} />
          </Part>
        </>
      )}
    </AccountDialogFrame>
  );

  function privateHint(items: ReadonlyMap<number, Name> | undefined, value: number | null) {
    return items && value !== null && !items.has(value) ? text('private-value') : undefined;
  }
}

/** Without the right to see this kind, there is nothing to choose. What the rule has stays. */
const listOf = <Item extends Name>(
  items: ReadonlyMap<number, Item> | undefined,
  isSeen: boolean,
): Item[] | undefined => (isSeen ? items && [...items.values()] : []);

/** Fields that belong together, with a heading. */
function Part({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  const heading = useId();
  return (
    <section className={styles.part} aria-labelledby={heading}>
      <h3 id={heading}>{title}</h3>
      {hint && <p className={formStyles.hint}>{hint}</p>}
      {children}
    </section>
  );
}

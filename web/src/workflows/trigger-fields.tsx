import { type ReactNode, useState } from 'react';
import formStyles from '../accounts/account-dialog.module.css';
import { ActionButton, IconButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import { GrowingTextField, TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { useFocusStays } from '../parts/focus.ts';
import { CrossIcon, PlusIcon } from '../parts/icons.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { matchingRules, ruleOf } from '../parts/matching.ts';
import { Action, MenuOf } from '../parts/menu.tsx';
import { SelectField } from '../parts/select-field.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import { type EntryForm, ManyNames, OneName, PlainTags, Switch } from './entry-fields.tsx';
import { triggerNames } from './words.ts';
import { type Condition, conditionNames, type Trigger, type TriggerType, triggers } from './workflow.ts';
import styles from './workflows.module.css';

const loadQuery = async () => (await import('../custom-fields/query-editor.tsx')).QueryEditor;

const triggerHelp = {
  1: 'workflow-started-help',
  2: 'workflow-added-help',
  3: 'workflow-updated-help',
  4: 'workflow-scheduled-help',
  5: 'workflow-manual-help',
} as const satisfies Record<TriggerType, PlainMessageId>;

const sourceNames = {
  1: 'workflow-source-folder',
  2: 'workflow-source-api',
  3: 'workflow-source-mail',
  4: 'workflow-source-page',
} as const satisfies Record<number, PlainMessageId>;

const conditionLabels = {
  filter_has_tags: 'condition-tags-any',
  filter_has_all_tags: 'condition-tags-all',
  filter_has_not_tags: 'condition-tags-none',
  filter_has_correspondent: 'condition-correspondent',
  filter_has_any_correspondents: 'condition-correspondents-any',
  filter_has_not_correspondents: 'condition-correspondents-none',
  filter_has_document_type: 'condition-type',
  filter_has_any_document_types: 'condition-types-any',
  filter_has_not_document_types: 'condition-types-none',
  filter_has_storage_path: 'condition-path',
  filter_has_any_storage_paths: 'condition-paths-any',
  filter_has_not_storage_paths: 'condition-paths-none',
  filter_custom_field_query: 'condition-fields',
} as const satisfies Record<Condition, PlainMessageId>;

const dateNames = {
  added: 'workflow-date-added',
  created: 'workflow-date-created',
  modified: 'workflow-date-modified',
  custom_field: 'workflow-date-field',
} as const satisfies Record<Trigger['schedule_date_field'], PlainMessageId>;

const isSet = (value: unknown) =>
  Array.isArray(value) ? value.length > 0 : value !== null && value !== '' && value !== undefined;
const emptyOf = (value: unknown) => (Array.isArray(value) ? [] : typeof value === 'string' ? '' : null);

/** When a workflow runs, and for which documents. */
export function TriggerFields({ form }: { form: EntryForm<Trigger> }) {
  const { text } = useLanguage();
  const { value, change, reasons } = form;
  const line = (name: 'filter_filename' | 'filter_path') => ({
    value: value[name],
    onChange: (next: string) => change({ [name]: next }),
    error: reasons[name],
  });
  return (
    <>
      <SelectField
        label={text('workflow-trigger-type')}
        value={String(value.type)}
        groups={[
          {
            title: '',
            options: Object.entries(triggerNames).map(([id, name]) => ({ id, label: text(name) })),
          },
        ]}
        onChange={(next) => change({ type: Number(next) as TriggerType })}
        hint={text(triggerHelp[value.type])}
        error={reasons.type}
      />
      {value.type === triggers.scheduled && <Schedule form={form} />}
      {value.type === triggers.started ? (
        <>
          <p className={styles.note}>{text('workflow-started-filters')}</p>
          <TextInputField
            {...line('filter_filename')}
            label={text('workflow-filename')}
            hint={text('workflow-filename-hint')}
          />
          <TextInputField
            {...line('filter_path')}
            label={text('workflow-path')}
            hint={text('workflow-path-hint')}
          />
          <OneName<Trigger>
            form={form}
            name="filter_mailrule"
            label={text('workflow-mail-rule')}
            items={form.lists.rules}
          />
          <fieldset className={styles.boxes}>
            <legend>{text('workflow-sources')}</legend>
            {Object.entries(sourceNames).map(([id, name]) => (
              <CheckField
                key={id}
                label={text(name)}
                // For the server, an empty list means all of them.
                value={!value.sources.length || value.sources.includes(Number(id))}
                onChange={(isOn) => {
                  const now = value.sources.length ? value.sources : Object.keys(sourceNames).map(Number);
                  const next = isOn ? [...now, Number(id)] : now.filter((one) => one !== Number(id));
                  // Without any source, the trigger would say "all" and look like "none".
                  if (next.length) change({ sources: next.toSorted((a, b) => a - b) });
                }}
              />
            ))}
          </fieldset>
        </>
      ) : (
        <>
          <TextInputField
            {...line('filter_filename')}
            label={text('workflow-filename')}
            hint={text('workflow-filename-hint')}
          />
          <TextRule form={form} />
          <Conditions form={form} />
        </>
      )}
    </>
  );
}

/** The text that a document must have. A trigger has no automatic rule, and "none" means any text here. */
function TextRule({ form }: { form: EntryForm<Trigger> }) {
  const { text } = useLanguage();
  const { value, change, reasons } = form;
  const rule = ruleOf(value.matching_algorithm);
  return (
    <>
      <SelectField
        label={text('workflow-text')}
        value={String(value.matching_algorithm)}
        groups={[
          {
            title: '',
            options: [
              { id: '0', label: text('workflow-any-text') },
              ...matchingRules
                .filter(({ hasPattern }) => hasPattern)
                .map(({ id, name, help }) => ({ id: String(id), label: text(name), note: text(help) })),
            ],
          },
        ]}
        onChange={(next) => change({ matching_algorithm: Number(next) })}
        hint={rule?.hasPattern ? text(rule.help) : undefined}
        error={reasons.matching_algorithm}
      />
      {value.matching_algorithm > 0 && (
        <>
          <TextInputField
            label={text('matching-pattern')}
            value={value.match}
            onChange={(match) => change({ match })}
            error={reasons.match}
          />
          <Switch<Trigger> form={form} name="is_insensitive" label={text('matching-ignore-case')} />
        </>
      )}
    </>
  );
}

/** The server has a minus for the days before the date. */
const signed = (days: number | null, isBefore: boolean) =>
  days === null ? null : isBefore && days !== 0 ? -Math.abs(days) : Math.abs(days);

function Schedule({ form }: { form: EntryForm<Trigger> }) {
  const { text } = useLanguage();
  const { value, change, reasons, lists } = form;
  const { schedule_offset_days: days } = value;
  // Zero days have no direction, but the user has chosen one.
  const [isBefore, setBefore] = useState((days ?? 0) < 0);
  const dates = lists.fields && new Map([...lists.fields].filter(([, field]) => field.data_type === 'date'));
  return (
    <>
      <SelectField
        label={text('workflow-date')}
        value={value.schedule_date_field}
        groups={[
          {
            title: '',
            options: (Object.keys(dateNames) as Trigger['schedule_date_field'][]).map((id) => ({
              id,
              label: text(dateNames[id]),
            })),
          },
        ]}
        onChange={(next) => change({ schedule_date_field: next })}
        error={reasons.schedule_date_field}
      />
      {value.schedule_date_field === 'custom_field' && (
        <OneName<Trigger>
          form={form}
          name="schedule_date_custom_field"
          label={text('workflow-date-custom')}
          items={dates}
        />
      )}
      <div className={formStyles.pair}>
        <WholeNumberField
          label={text('workflow-offset')}
          value={days === null ? null : Math.abs(days)}
          onChange={(next) => change({ schedule_offset_days: signed(next, isBefore) })}
          error={reasons.schedule_offset_days}
        />
        <SelectField
          label={text('workflow-direction')}
          value={isBefore ? 'before' : 'after'}
          groups={[
            {
              title: '',
              options: [
                { id: 'after', label: text('workflow-after') },
                { id: 'before', label: text('workflow-before') },
              ],
            },
          ]}
          onChange={(next) => {
            setBefore(next === 'before');
            change({ schedule_offset_days: signed(days, next === 'before') });
          }}
        />
      </div>
      <Switch<Trigger>
        form={form}
        name="schedule_is_recurring"
        label={text('workflow-repeat')}
        hint={text('workflow-repeat-hint')}
      />
      {value.schedule_is_recurring && (
        <WholeNumberField
          label={text('workflow-interval')}
          value={value.schedule_recurring_interval_days}
          onChange={(schedule_recurring_interval_days) => change({ schedule_recurring_interval_days })}
          error={reasons.schedule_recurring_interval_days}
        />
      )}
    </>
  );
}

/** Each kind of a condition once. Only the ones that the user has added are there. */
function Conditions({ form }: { form: EntryForm<Trigger> }) {
  const { text } = useLanguage();
  const { value, change } = form;
  const [added, setAdded] = useState<readonly Condition[]>(() =>
    conditionNames.filter((name) => isSet(value[name]) || form.typed[name]),
  );
  const { ref, ...stays } = useFocusStays();
  const shown = [...added, ...conditionNames.filter((name) => !added.includes(name) && isSet(value[name]))];
  const free = conditionNames.filter(
    (name) => !shown.includes(name) && (name !== 'filter_custom_field_query' || form.lists.fields),
  );
  const remove = (name: Condition) => {
    setAdded(shown.filter((one) => one !== name));
    form.onTyped(name, undefined);
    change({ [name]: emptyOf(value[name]) });
  };
  return (
    <section className={styles.conditions} aria-label={text('conditions')}>
      <h4>{text('conditions')}</h4>
      <p className={styles.note}>{text(shown.length ? 'conditions-help' : 'conditions-none')}</p>
      <ul
        ref={(list) => {
          ref.current = list;
        }}
        {...stays}
      >
        {shown.map((name) => (
          <li key={name}>
            <ConditionField name={name} form={form} remove={() => remove(name)} />
            <IconButton
              label={text('condition-remove', { name: text(conditionLabels[name]) })}
              icon={<CrossIcon />}
              onPress={() => remove(name)}
            />
          </li>
        ))}
      </ul>
      {free.length > 0 && (
        <MenuOf
          aria-label={text('condition-add')}
          button={
            <ActionButton>
              <PlusIcon />
              {text('condition-add')}
            </ActionButton>
          }
        >
          {free.map((name) => (
            <Action
              key={name}
              id={name}
              onAction={() => {
                if (name === 'filter_custom_field_query') form.onTyped(name, { text: '', isLeft: false });
                setAdded([...shown, name]);
              }}
            >
              {text(conditionLabels[name])}
            </Action>
          ))}
        </MenuOf>
      )}
    </section>
  );
}

function ConditionField({
  name,
  form,
  remove,
}: {
  name: Condition;
  form: EntryForm<Trigger>;
  remove: () => void;
}): ReactNode {
  const { text } = useLanguage();
  const { lists, value, change, reasons } = form;
  const label = text(conditionLabels[name]);
  switch (name) {
    case 'filter_has_tags':
    case 'filter_has_all_tags':
    case 'filter_has_not_tags':
      return <PlainTags<Trigger> form={form} name={name} label={label} items={lists.tags} />;
    case 'filter_has_correspondent':
      return <OneName<Trigger> form={form} name={name} label={label} items={lists.correspondents} />;
    case 'filter_has_document_type':
      return <OneName<Trigger> form={form} name={name} label={label} items={lists.types} />;
    case 'filter_has_storage_path':
      return <OneName<Trigger> form={form} name={name} label={label} items={lists.paths} />;
    case 'filter_has_any_correspondents':
    case 'filter_has_not_correspondents':
      return <ManyNames<Trigger> form={form} name={name} label={label} items={lists.correspondents} />;
    case 'filter_has_any_document_types':
    case 'filter_has_not_document_types':
      return <ManyNames<Trigger> form={form} name={name} label={label} items={lists.types} />;
    case 'filter_has_any_storage_paths':
    case 'filter_has_not_storage_paths':
      return <ManyNames<Trigger> form={form} name={name} label={label} items={lists.paths} />;
    case 'filter_custom_field_query':
      if (!lists.fields)
        return (
          <GrowingTextField
            isCode
            isReadOnly
            label={label}
            value={value[name]}
            onChange={() => {}}
            error={reasons[name]}
          />
        );
      return (
        <div>
          <h4>{label}</h4>
          <LaterPart
            load={loadQuery}
            failedLabel={label}
            fields={lists.fields}
            query={value[name]}
            unfinished={form.typed[name]?.text}
            onDraft={(draft) =>
              form.onTyped(name, draft === undefined ? undefined : { text: draft, isLeft: false })
            }
            onChange={(filter_custom_field_query) =>
              filter_custom_field_query ? change({ filter_custom_field_query }) : remove()
            }
          />
          {reasons[name] && <p role="alert">{reasons[name]}</p>}
        </div>
      );
  }
}

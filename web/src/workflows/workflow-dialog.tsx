import { type ReactNode, useEffect, useRef, useState } from 'react';
import { AccountDialogFrame, useNotices } from '../accounts/dialog-frame.tsx';
import { type RecordKind, useRecordForm } from '../accounts/use-record-form.ts';
import { isChanged } from '../documents/draft.ts';
import { ActionButton } from '../parts/button.tsx';
import { CheckField } from '../parts/check-field.tsx';
import type { Typed } from '../parts/choice-fields.tsx';
import { TextInputField, WholeNumberField } from '../parts/fields.tsx';
import { PlusIcon, TrashIcon } from '../parts/icons.tsx';
import { LaterPart } from '../parts/later-part.tsx';
import { hasMouse } from '../parts/media.ts';
import { Message } from '../parts/message.tsx';
import { OrderList } from '../parts/order-list.tsx';
import { ignoreSecondClick } from '../parts/second-click.ts';
import { useMyself } from '../start/app.tsx';
import type { PlainMessageId } from '../text/catalog.ts';
import { useLanguage } from '../text/language.tsx';
import type { EntryForm } from './entry-fields.tsx';
import { isRunning, offeredActions, trashNotice } from './parts.ts';
import {
  changeWorkflow,
  createWorkflow,
  loadWorkflowsAgain,
  type PartName,
  readWorkflow,
  reasonsAt,
} from './requests.ts';
import { Due, hasSchedule, useScheduleCount } from './schedule-question.tsx';
import { TriggerFields } from './trigger-fields.tsx';
import { type ListName, type Lists, useLists } from './use-lists.ts';
import { actionNames, triggerNames } from './words.ts';
import {
  type Action,
  type ActionType,
  actionFields,
  actions,
  firstWorkflow,
  mailChanged,
  newAction,
  newTrigger,
  nextKey,
  problemsOfAction,
  problemsOfTrigger,
  sentOf,
  type Trigger,
  type TriggerType,
  trashesAll,
  triggerFields,
  type Workflow,
  type WorkflowFields,
  workflowFieldsOf,
} from './workflow.ts';
import styles from './workflows.module.css';

const namesOf = (pairs: readonly { name: string }[]) =>
  pairs
    .map((p) => p.name)
    .filter(Boolean)
    .join(', ');

const listNames = {
  tags: 'title-tags',
  correspondents: 'title-correspondents',
  types: 'title-document-types',
  paths: 'title-storage-paths',
  fields: 'title-custom-fields',
  rules: 'mail-rules',
  users: 'access-users',
  groups: 'access-groups',
} as const satisfies Record<ListName, PlainMessageId>;

const problemTexts = {
  match: 'workflow-match-missing',
  filter_filename: 'workflow-filter-missing',
  schedule_offset_days: 'workflow-days-missing',
  schedule_recurring_interval_days: 'workflow-days-missing',
  schedule_date_custom_field: 'workflow-field-missing',
  to: 'workflow-to-missing',
  subject: 'workflow-text-missing',
  body: 'workflow-text-missing',
  url: 'workflow-url-missing',
  params: 'workflow-pairs-wrong',
  headers: 'workflow-pairs-wrong',
  passwords: 'workflow-passwords-missing',
  ai_suggestion_fields: 'workflow-suggested-missing',
} as const satisfies Record<string, PlainMessageId>;

interface Props {
  /** Without it, the dialog creates one. */
  id?: number | undefined;
  /** The entries of a new workflow. */
  first?: WorkflowFields | undefined;
  isOpen: boolean;
  onClose: () => void;
}

const loadActionFields = async () => (await import('./action-fields.tsx')).ActionFields;

/** Creates or changes a workflow. */
export function WorkflowDialog(props: Props) {
  // Each opening begins from new, so no password stays in the page.
  return props.isOpen ? <OpenDialog {...props} /> : null;
}

/** The stored workflow of the last reading, because a request has only what differs from it. */
const kindFrom = (first: WorkflowFields): RecordKind<WorkflowFields, Workflow> => {
  let stored: Workflow | undefined;
  return {
    name: 'workflow',
    first,
    read: async (id) => {
      stored = await readWorkflow(id);
      return stored;
    },
    fieldsOf: workflowFieldsOf,
    create: (fields) => createWorkflow({ name: '', triggers: [], actions: [], ...sentOf(fields) }),
    change: (id, changes) => changeWorkflow(id, sentOf(changes, stored)),
    // A concurrent edit can make a new action apply to a different set of documents.
    needsLook: (entered, now) =>
      entered.enabled !== now.enabled ||
      JSON.stringify(entered.triggers) !== JSON.stringify(now.triggers) ||
      JSON.stringify(entered.actions) !== JSON.stringify(now.actions),
    texts: ['name'],
    loadAgain: loadWorkflowsAgain,
  };
};

/** The lists of the form without their objects. */
const workflowOf = ({ triggers, actions }: WorkflowFields) => ({
  triggers: triggers.entries,
  actions: actions.entries,
});

/** The fields of a mail and of a webhook stand together in one field of the action. */
const nested = { email: ['to', 'subject', 'body'], webhook: ['url', 'params', 'headers', 'body'] };
const nestedIn = (part: PartName, type: number, name: string): 'email' | 'webhook' | undefined => {
  if (part !== 'actions') return undefined;
  const place = type === 3 ? 'email' : type === 4 ? 'webhook' : undefined;
  return place && nested[place].includes(name) ? place : undefined;
};

const shownFields = (part: PartName, type: TriggerType | ActionType): readonly string[] =>
  part === 'triggers' ? triggerFields(type as TriggerType) : actionFields(type as ActionType);

/** Reasons that no field of the entry shows. The server says of a webhook only that something in it is wrong. */
const otherReasons = (
  part: PartName,
  { type }: Trigger | Action,
  reasons: Record<string, string>,
): string[] => {
  const shown = shownFields(part, type);
  return Object.entries(reasons)
    .filter(([name]) => {
      if (name === 'type' || nestedIn(part, type, name)) return false;
      return name === 'email' || name === 'webhook' || !shown.includes(name);
    })
    .map(([, reason]) => reason);
};

const partName = { triggers: 'workflow-triggers', actions: 'workflow-actions' } as const;

function OpenDialog({ id, first = firstWorkflow, onClose }: Props) {
  const { text } = useLanguage();
  const { settings, user } = useMyself();
  const notices = useNotices(onClose);
  const [kind] = useState(() => kindFrom(first));
  const form = useRecordForm({
    kind,
    id,
    onSaved: ({ fields, isNew }) => notices.saved(fields.name, isNew),
    onFailed: ({ name }, error) => notices.failed(name, error),
  });
  const { values, isNew, reasons, failure } = form;
  const { lists, missing, loadAgain } = useLists();
  const [typed, setTyped] = useState<Readonly<Record<string, Typed>>>({});
  const [refusal, setRefusal] = useState<object>();
  /** What the last request had. A reason of the server names a position in it. */
  const [sent, setSent] = useState<WorkflowFields>();
  const [open, setOpen] = useState<ReadonlySet<string>>(new Set());
  const [expanded, setExpanded] = useState({ triggers: true, actions: true });
  const [isSorting, setSorting] = useState(false);
  // A new entry must never inherit a removed entry's confirmation or server error.
  const next = useRef(Math.min(nextKey(first.triggers.entries), nextKey(first.actions.entries)));
  const show = (keys: readonly string[]) => {
    if (!keys.length) return;
    const actions = keys.some((key) => key.startsWith('actions:'));
    if (actions) setSorting(false);
    setExpanded((present) => ({
      triggers: present.triggers || keys.some((key) => key.startsWith('triggers:')),
      actions: present.actions || actions,
    }));
    setOpen((present) => new Set([...present, ...keys]));
  };

  const entriesOf = (part: PartName): readonly (Trigger | Action)[] => values?.[part].entries ?? [];
  const problemsOf = (part: PartName, one: Trigger | Action): object => {
    const stored = form.draft?.stored[part].entries.find((other) => other.id === one.id);
    if (one.id !== undefined && JSON.stringify(stored) === JSON.stringify(one)) return {};
    return part === 'triggers' ? problemsOfTrigger(one as Trigger) : problemsOfAction(one as Action);
  };
  const placeOf = (part: PartName, one: { key: number }) => `${part}:${one.key}`;
  const isUnfinished = (part: PartName, one: Trigger | Action) => {
    if (Object.keys(problemsOf(part, one)).length > 0) return true;
    // Keep unfinished input for the way back. Only fields sent with this type can prevent a save.
    const prefix = `${placeOf(part, one)}:`;
    const shown = shownFields(part, one.type);
    return Object.keys(typed).some((key) => {
      if (!key.startsWith(prefix)) return false;
      const name = key.slice(prefix.length);
      if (name.startsWith('value:') || name.startsWith('name:'))
        return shown.includes('assign_custom_fields');
      return shown.includes(name);
    });
  };
  const unfinished = (['triggers', 'actions'] as const).flatMap((part) =>
    entriesOf(part)
      .filter((one) => isUnfinished(part, one))
      .map((one) => placeOf(part, one)),
  );
  const hasNoOrder = !!values && values.order === null;
  const isIncomplete = unfinished.length > 0 || hasNoOrder;
  const schedule =
    !isIncomplete && values && hasSchedule(values) && (values.enabled || isNew) ? values.triggers : undefined;
  const count = useScheduleCount(form.stored, schedule, 400);
  const warning =
    values?.enabled && trashesAll(workflowOf(values)) ? text('workflow-trashes-all') : undefined;

  // An entry with a reason opens, once for each answer. After that, the user can close it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: only a new failure opens them
  useEffect(() => {
    if (!failure || !sent) return;
    show(
      (['triggers', 'actions'] as const).flatMap((part) =>
        sent[part].entries
          .filter((_, position) => Object.keys(reasonsAt(failure, part, position)).length > 0)
          .map((one) => placeOf(part, one)),
      ),
    );
  }, [failure]);

  /** The words of the server count for the value that it got, and those of the page after the first try. */
  const reasonsOf = (part: PartName, one: Trigger | Action): Record<string, string> => {
    const position = sent?.[part].entries.findIndex(({ key }) => key === one.key) ?? -1;
    const before = sent?.[part].entries[position] as Record<string, unknown> | undefined;
    const now = one as unknown as Record<string, unknown>;
    const isOld = (name: string) => {
      const field = name in now ? name : nestedIn(part, one.type, name);
      // A reason for the whole entry is old as soon as anything in it is another one.
      return JSON.stringify(field ? before?.[field] : before) !== JSON.stringify(field ? now[field] : now);
    };
    const ofServer = Object.entries(position < 0 ? {} : reasonsAt(failure, part, position));
    const ofPage = refusal ? Object.keys(problemsOf(part, one)) : [];
    return {
      ...Object.fromEntries(ofServer.filter(([name]) => !isOld(name))),
      ...Object.fromEntries(ofPage.map((name) => [name, text(problemTexts[name as 'to'])])),
    };
  };

  const formOf = <One extends Trigger | Action>(part: PartName, one: One): EntryForm<One> => {
    const place = placeOf(part, one);
    return {
      value: one,
      change: (changes) => {
        const entries = entriesOf(part).map((other) =>
          other.key === one.key ? { ...other, ...changes } : other,
        );
        form.change(part, { entries } as WorkflowFields[PartName]);
      },
      reasons: reasonsOf(part, one),
      typed: Object.fromEntries(
        Object.entries(typed)
          .filter(([name]) => name.startsWith(`${place}:`))
          .map(([name, value]) => [name.slice(place.length + 1), value]),
      ),
      onTyped: (name, next) =>
        setTyped((present) => {
          const { [`${place}:${name}`]: _gone, ...others } = present;
          return next ? { ...others, [`${place}:${name}`]: next } : others;
        }),
      lists,
    };
  };
  const add = (part: PartName) => {
    const entries = entriesOf(part);
    const key = next.current--;
    const one = part === 'triggers' ? newTrigger(key) : newAction(key);
    form.change(part, { entries: [...entries, one] } as WorkflowFields[PartName]);
    show([placeOf(part, one)]);
  };
  const remove = (part: PartName, one: Trigger | Action) => {
    form.change(part, {
      entries: entriesOf(part).filter(({ key }) => key !== one.key),
    } as WorkflowFields[PartName]);
    setTyped((present) =>
      Object.fromEntries(
        Object.entries(present).filter(([name]) => !name.startsWith(`${placeOf(part, one)}:`)),
      ),
    );
  };
  const partProps = (part: PartName) => ({
    part,
    expanded: expanded[part],
    onExpand: (value: boolean) => setExpanded((present) => ({ ...present, [part]: value })),
    isOpen: (one: { key: number }) => open.has(placeOf(part, one)),
    onToggle: (one: { key: number }, isOpen: boolean) =>
      setOpen((present) => {
        const next = new Set(present);
        if (isOpen) next.add(placeOf(part, one));
        else next.delete(placeOf(part, one));
        return next;
      }),
    onAdd: () => add(part),
    onRemove: (one: Trigger | Action) => remove(part, one),
  });
  const conflictText = (name: keyof WorkflowFields) => {
    const { [name]: value } = form.draft?.stored ?? firstWorkflow;
    if (typeof value === 'boolean') return text(value ? 'workflow-on' : 'workflow-off');
    if (value && typeof value === 'object')
      return text('workflow-other-entries', { count: value.entries.length });
    return value === null ? text('no-value') : String(value);
  };
  const fieldNames = {
    name: 'name',
    order: 'mail-order',
    enabled: 'workflow-enabled',
    ...partName,
  } as const satisfies Record<keyof WorkflowFields, PlainMessageId>;

  const mail = values?.actions.entries.filter((one) => one.type === actions.mail) ?? [];
  const needsReview = !!form.stored?.mail_needs_review && mail.length > 0;
  const hooks = values?.actions.entries.filter((one) => one.type === actions.webhook) ?? [];
  const reviewHooks = !!form.stored?.webhook_needs_review && hooks.length > 0;
  const trash =
    values &&
    trashNotice(settings, {
      ...workflowOf(values),
      id: form.draft && !isChanged(form.draft) ? form.stored?.id : undefined,
      mail_needs_review: needsReview && !values.actions.approveMail,
      webhook_needs_review: reviewHooks && !values.actions.approveWebhooks,
    });
  return (
    <AccountDialogFrame
      title={isNew ? text('new-workflow') : text('edit-workflow')}
      form={form}
      isEmpty={!values?.name.trim()}
      fields={[...Object.keys(fieldNames)]}
      isIncomplete={isIncomplete}
      canSave={
        (!needsReview ||
          !!values?.actions.approveMail ||
          !!(values && form.stored && !mailChanged(values.actions.entries, form.stored))) &&
        (!schedule || (count !== undefined && (!values?.enabled || count.result?.due != null)))
      }
      note={
        schedule ? (
          <>
            <Due count={count} /> {warning}
          </>
        ) : (
          warning
        )
      }
      isNoteAlarm={!!warning || (count !== undefined && count.result?.due == null)}
      refusal={refusal}
      onSubmit={() => {
        setRefusal(isIncomplete ? {} : undefined);
        if (isIncomplete) return show(unfinished);
        setSent(values);
        form.save();
      }}
      onClose={onClose}
      conflicts={form.conflicts.map((name) => ({ field: text(fieldNames[name]), value: conflictText(name) }))}
    >
      {values && (
        <>
          {missing.length > 0 && <MissingLists names={missing} onAgain={loadAgain} />}
          {form.stored?.schedule_needs_review && (
            <Message kind="alarm">{text('workflow-restored-schedule')}</Message>
          )}
          {reviewHooks && (
            <>
              <Message kind="alarm">{text('workflow-hook-paused')}</Message>
              <ul>
                {hooks.map(({ key, webhook }) => (
                  <li key={key}>
                    <bdi className={styles.recipients}>{webhook.url}</bdi>
                    <strong>
                      {text(
                        webhook.use_params && webhook.include_document
                          ? 'workflow-mail-original'
                          : 'workflow-hook-no-file',
                      )}
                    </strong>
                    {webhook.include_document && (
                      <div>{text(webhook.use_params ? 'workflow-hook-form' : 'workflow-hook-text-only')}</div>
                    )}
                    {webhook.use_params && webhook.params.some((pair) => pair.name) && (
                      <dl className={styles.recipients}>
                        <dt>{text('workflow-params')}</dt>
                        <dd>
                          <bdi>{namesOf(webhook.params)}</bdi>
                        </dd>
                      </dl>
                    )}
                    {webhook.headers.some((pair) => pair.name) && (
                      <dl className={styles.recipients}>
                        <dt>{text('workflow-headers')}</dt>
                        <dd>
                          <bdi>{namesOf(webhook.headers)}</bdi>
                        </dd>
                      </dl>
                    )}
                  </li>
                ))}
              </ul>
              <CheckField
                label={text('workflow-hook-approve')}
                value={!!values.actions.approveWebhooks}
                onChange={(approveWebhooks) => form.change('actions', { ...values.actions, approveWebhooks })}
              />
            </>
          )}
          {needsReview && (
            <>
              <Message kind="alarm">{text('workflow-mail-paused')}</Message>
              <ul>
                {mail.map(({ key, email }) => (
                  <li key={key}>
                    <bdi className={styles.recipients}>{email.to}</bdi>
                    <strong>
                      {text(email.include_document ? 'workflow-mail-original' : 'workflow-mail-text')}
                    </strong>
                  </li>
                ))}
              </ul>
              <CheckField
                label={text('workflow-mail-approve')}
                value={!!values.actions.approveMail}
                onChange={(approveMail) => form.change('actions', { ...values.actions, approveMail })}
              />
            </>
          )}
          <TextInputField
            label={text('name')}
            value={values.name}
            onChange={(name) => form.change('name', name)}
            error={reasons.name}
            autoFocus={isNew || hasMouse()}
          />
          <WholeNumberField
            label={text('mail-order')}
            value={values.order}
            onChange={(order) => form.change('order', order)}
            hint={text('workflow-order-hint')}
            error={hasNoOrder && refusal ? text('mail-order-missing') : reasons.order}
          />
          <CheckField
            label={text('workflow-enabled')}
            value={values.enabled}
            onChange={(enabled) => form.change('enabled', enabled)}
            error={reasons.enabled}
          />
          <Part
            {...partProps('triggers')}
            entries={values.triggers.entries}
            titleOf={({ type }) => text(triggerNames[type])}
            isWaiting={({ type }) => !isRunning(settings, 'triggers', type)}
          >
            {(one) => (
              <>
                <OtherReasons reasons={otherReasons('triggers', one, reasonsOf('triggers', one))} />
                <TriggerFields form={formOf('triggers', one)} />
              </>
            )}
          </Part>
          <Part
            {...partProps('actions')}
            entries={values.actions.entries}
            titleOf={({ type }) => text(actionNames[type])}
            isWaiting={({ type }) => !isRunning(settings, 'actions', type, values.triggers.entries)}
            isSorting={isSorting}
            onSort={setSorting}
            onOrder={(keys) =>
              form.change('actions', {
                entries: keys.flatMap((key) => values.actions.entries.find((one) => one.key === key) ?? []),
              })
            }
          >
            {(one) => (
              <>
                <OtherReasons reasons={otherReasons('actions', one, reasonsOf('actions', one))} />
                {one.type === 6 && trash && <Message kind="alarm">{text(trash)}</Message>}
                <LaterPart
                  load={loadActionFields}
                  form={formOf('actions', one)}
                  offered={offeredActions(settings, values.triggers.entries).filter(
                    (type) => user.is_superuser || (type !== actions.mail && type !== actions.webhook),
                  )}
                />
              </>
            )}
          </Part>
        </>
      )}
    </AccountDialogFrame>
  );
}

const OtherReasons = ({ reasons }: { reasons: readonly string[] }) =>
  reasons.length > 0 && <Message kind="alarm">{reasons.join(' ')}</Message>;

function MissingLists({ names, onAgain }: { names: readonly (keyof Lists)[]; onAgain: () => void }) {
  const { text } = useLanguage();
  return (
    <Message kind="alarm" actions={<ActionButton onPress={onAgain}>{text('try-again')}</ActionButton>}>
      {text('workflow-lists-missing', { names: names.map((name) => text(listNames[name])).join(', ') })}
    </Message>
  );
}

interface PartEntry {
  key: number;
  id?: number | undefined;
}

/** The triggers or the actions. Each entry opens and closes, and the user can take it away. */
function Part<One extends PartEntry>({
  part,
  expanded,
  onExpand,
  isSorting = false,
  onSort,
  entries,
  titleOf,
  isWaiting,
  isOpen,
  onToggle,
  onAdd,
  onRemove,
  onOrder,
  children,
}: {
  part: PartName;
  expanded: boolean;
  onExpand: (value: boolean) => void;
  isSorting?: boolean;
  onSort?: (value: boolean) => void;
  entries: readonly One[];
  titleOf: (one: One) => string;
  /** Depaper stores this type and does not run it yet. */
  isWaiting: (one: One) => boolean;
  isOpen: (one: One) => boolean;
  onToggle: (one: One, isOpen: boolean) => void;
  onAdd: () => void;
  onRemove: (one: One) => void;
  /** For entries whose order counts. */
  onOrder?: (keys: number[]) => void;
  children: (one: One) => ReactNode;
}) {
  const { text } = useLanguage();
  const [asking, setAsking] = useState<number>();
  const isTriggers = part === 'triggers';
  const numbered = (one: One, index: number) =>
    text('workflow-entry', { number: index + 1, name: titleOf(one) });
  return (
    <details open={expanded} onToggle={(event) => onExpand(event.currentTarget.open)} className={styles.part}>
      <summary>
        <h3>
          {text(isTriggers ? 'workflow-triggers-count' : 'workflow-actions-count', { count: entries.length })}
        </h3>
      </summary>
      <p className={styles.note}>{text(isTriggers ? 'workflow-triggers-hint' : 'workflow-actions-hint')}</p>
      {onOrder && isSorting && entries.length > 1 ? (
        <OrderList
          label={text('workflow-order')}
          entries={entries.map((one, index) => ({ id: one.key, title: numbered(one, index) }))}
          onOrder={onOrder}
        />
      ) : (
        entries.map((one, index) => (
          <details
            key={one.key}
            className={styles.entry}
            open={isOpen(one)}
            onToggle={({ currentTarget }) => onToggle(one, currentTarget.open)}
          >
            <summary>
              <h4>{numbered(one, index)}</h4>
              {one.id !== undefined && (
                <span className={styles.id}>{text('workflow-id', { id: String(one.id) })}</span>
              )}
              {isWaiting(one) && <span className={styles.waiting}>{text('workflow-waits')}</span>}
            </summary>
            {isOpen(one) && (
              <div className={styles.fields}>
                {isWaiting(one) && (
                  <Message kind="alarm">
                    {text(isTriggers ? 'workflow-trigger-waits' : 'workflow-action-waits')}
                  </Message>
                )}
                {children(one)}
                {asking === one.key ? (
                  <Message
                    kind="alarm"
                    actions={
                      <>
                        <ActionButton onPress={() => onRemove(one)}>
                          {text('workflow-entry-remove')}
                        </ActionButton>
                        <ActionButton autoFocus onPress={() => setAsking(undefined)}>
                          {text('cancel')}
                        </ActionButton>
                      </>
                    }
                  >
                    {text(isTriggers ? 'workflow-trigger-ask' : 'workflow-action-ask')}
                  </Message>
                ) : (
                  <div>
                    <ActionButton
                      aria-label={text('workflow-entry-remove-of', {
                        action: text(isTriggers ? 'workflow-trigger-remove' : 'workflow-action-remove'),
                        name: numbered(one, index),
                      })}
                      onPress={() => {
                        ignoreSecondClick();
                        setAsking(one.key);
                      }}
                    >
                      <TrashIcon />
                      {text(isTriggers ? 'workflow-trigger-remove' : 'workflow-action-remove')}
                    </ActionButton>
                  </div>
                )}
              </div>
            )}
          </details>
        ))
      )}
      <div className={styles.buttons}>
        <ActionButton onPress={onAdd}>
          <PlusIcon />
          {text(isTriggers ? 'workflow-add-trigger' : 'workflow-add-action')}
        </ActionButton>
        {onSort && entries.length > 1 && (
          <ActionButton aria-pressed={isSorting} onPress={() => onSort(!isSorting)}>
            {text(isSorting ? 'workflow-sorted' : 'workflow-sort')}
          </ActionButton>
        )}
      </div>
    </details>
  );
}

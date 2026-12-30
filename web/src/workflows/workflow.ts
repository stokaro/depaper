import type { components } from '../api/schema.ts';
import { triggers } from './triggers.ts';

/** What the page for workflows knows without a page: which fields an entry has, and what goes to the server. */

type Schemas = components['schemas'];
export type Workflow = Schemas['Workflow'];
export type StoredTrigger = Schemas['WorkflowTrigger'];
export type StoredAction = Schemas['WorkflowAction'];
type SentWorkflow = Schemas['WorkflowRequest'];
type SentTrigger = NonNullable<SentWorkflow['triggers']>[number];
type SentAction = NonNullable<SentWorkflow['actions']>[number];

export { triggers };
export type TriggerType = (typeof triggers)[keyof typeof triggers];
export const actions = {
  assign: 1,
  remove: 2,
  mail: 3,
  webhook: 4,
  passwords: 5,
  trash: 6,
  remoteOcr: 7,
  suggestions: 8,
} as const;
export type ActionType = (typeof actions)[keyof typeof actions];

/** One line of the parameters or the headers of a webhook. */
export interface Pair {
  name: string;
  value: string;
  original?: number | boolean;
  needsValue?: boolean;
}

export interface Webhook {
  url: string;
  use_params: boolean;
  as_json: boolean;
  params: readonly Pair[];
  body: string;
  headers: readonly Pair[];
  include_document: boolean;
}

export interface Email {
  subject: string;
  body: string;
  to: string;
  include_document: boolean;
}

/** An entry of the dialog. The key stays while the user moves it. Only a stored one has an ID. */
interface Entry {
  key: number;
  id?: number | undefined;
}

export interface Trigger extends Entry {
  type: TriggerType;
  sources: readonly number[];
  filter_filename: string;
  filter_path: string;
  filter_mailrule: number | null;
  matching_algorithm: number;
  match: string;
  is_insensitive: boolean;
  filter_has_tags: number[];
  filter_has_all_tags: number[];
  filter_has_not_tags: number[];
  filter_has_correspondent: number | null;
  filter_has_any_correspondents: number[];
  filter_has_not_correspondents: number[];
  filter_has_document_type: number | null;
  filter_has_any_document_types: number[];
  filter_has_not_document_types: number[];
  filter_has_storage_path: number | null;
  filter_has_any_storage_paths: number[];
  filter_has_not_storage_paths: number[];
  filter_custom_field_query: string;
  schedule_offset_days: number | null;
  schedule_is_recurring: boolean;
  schedule_recurring_interval_days: number | null;
  schedule_date_field: 'added' | 'created' | 'modified' | 'custom_field';
  schedule_date_custom_field: number | null;
}

export interface Action extends Entry {
  type: ActionType;
  assign_title: string;
  assign_tags: number[];
  assign_correspondent: number | null;
  assign_document_type: number | null;
  assign_storage_path: number | null;
  assign_custom_fields: number[];
  assign_custom_fields_values: Readonly<Record<string, unknown>>;
  assign_owner: number | null;
  assign_view_users: number[];
  assign_view_groups: number[];
  assign_change_users: number[];
  assign_change_groups: number[];
  remove_tags: number[];
  remove_all_tags: boolean;
  remove_correspondents: number[];
  remove_all_correspondents: boolean;
  remove_document_types: number[];
  remove_all_document_types: boolean;
  remove_storage_paths: number[];
  remove_all_storage_paths: boolean;
  remove_custom_fields: number[];
  remove_all_custom_fields: boolean;
  remove_owners: number[];
  remove_all_owners: boolean;
  remove_view_users: number[];
  remove_view_groups: number[];
  remove_change_users: number[];
  remove_change_groups: number[];
  remove_all_permissions: boolean;
  email: Email;
  webhook: Webhook;
  passwords: string;
  ai_suggestion_fields: readonly string[];
  ai_create_missing: boolean;
  ai_overwrite_existing: boolean;
}

/** The entries of the dialog. The lists stand in an object, because their order counts and nobody can merge them. */
export interface WorkflowFields {
  name: string;
  order: number | null;
  enabled: boolean;
  triggers: { entries: readonly Trigger[] };
  actions: { entries: readonly Action[]; approveMail?: boolean; approveWebhooks?: boolean };
}

const firstEmail: Email = { subject: '', body: '', to: '', include_document: false };
const firstWebhook: Webhook = {
  url: '',
  use_params: true,
  as_json: false,
  params: [],
  body: '',
  headers: [],
  include_document: false,
};

export const newTrigger = (key: number): Trigger => ({
  key,
  type: triggers.started,
  sources: [1, 2, 3, 4],
  filter_filename: '',
  filter_path: '',
  filter_mailrule: null,
  matching_algorithm: 0,
  match: '',
  is_insensitive: true,
  filter_has_tags: [],
  filter_has_all_tags: [],
  filter_has_not_tags: [],
  filter_has_correspondent: null,
  filter_has_any_correspondents: [],
  filter_has_not_correspondents: [],
  filter_has_document_type: null,
  filter_has_any_document_types: [],
  filter_has_not_document_types: [],
  filter_has_storage_path: null,
  filter_has_any_storage_paths: [],
  filter_has_not_storage_paths: [],
  filter_custom_field_query: '',
  schedule_offset_days: 0,
  schedule_is_recurring: false,
  schedule_recurring_interval_days: 1,
  schedule_date_field: 'added',
  schedule_date_custom_field: null,
});

export const newAction = (key: number): Action => ({
  key,
  type: actions.assign,
  assign_title: '',
  assign_tags: [],
  assign_correspondent: null,
  assign_document_type: null,
  assign_storage_path: null,
  assign_custom_fields: [],
  assign_custom_fields_values: {},
  assign_owner: null,
  assign_view_users: [],
  assign_view_groups: [],
  assign_change_users: [],
  assign_change_groups: [],
  remove_tags: [],
  remove_all_tags: false,
  remove_correspondents: [],
  remove_all_correspondents: false,
  remove_document_types: [],
  remove_all_document_types: false,
  remove_storage_paths: [],
  remove_all_storage_paths: false,
  remove_custom_fields: [],
  remove_all_custom_fields: false,
  remove_owners: [],
  remove_all_owners: false,
  remove_view_users: [],
  remove_view_groups: [],
  remove_change_users: [],
  remove_change_groups: [],
  remove_all_permissions: false,
  email: firstEmail,
  webhook: firstWebhook,
  passwords: '',
  ai_suggestion_fields: [],
  ai_create_missing: false,
  ai_overwrite_existing: false,
});

export const firstWorkflow: WorkflowFields = {
  name: '',
  order: 0,
  enabled: true,
  triggers: { entries: [] },
  actions: { entries: [] },
};

const conditions = [
  'filter_has_tags',
  'filter_has_all_tags',
  'filter_has_not_tags',
  'filter_has_correspondent',
  'filter_has_any_correspondents',
  'filter_has_not_correspondents',
  'filter_has_document_type',
  'filter_has_any_document_types',
  'filter_has_not_document_types',
  'filter_has_storage_path',
  'filter_has_any_storage_paths',
  'filter_has_not_storage_paths',
  'filter_custom_field_query',
] as const satisfies (keyof Trigger)[];
export type Condition = (typeof conditions)[number];
export const conditionNames: readonly Condition[] = conditions;

const ofDocument = [
  'filter_filename',
  'matching_algorithm',
  'match',
  'is_insensitive',
  ...conditions,
] as const satisfies (keyof Trigger)[];

/** The fields that count for a type. No others go to the server. */
export const triggerFields = (type: TriggerType): readonly (keyof Trigger)[] => {
  if (type === triggers.started) return ['sources', 'filter_filename', 'filter_path', 'filter_mailrule'];
  if (type !== triggers.scheduled) return ofDocument;
  return [
    ...ofDocument,
    'schedule_offset_days',
    'schedule_is_recurring',
    'schedule_recurring_interval_days',
    'schedule_date_field',
    'schedule_date_custom_field',
  ];
};

const allActionFields = Object.keys(newAction(0)) as (keyof Action)[];
const beginningWith = (start: string) => allActionFields.filter((name) => name.startsWith(start));
const ofActions: Record<ActionType, readonly (keyof Action)[]> = {
  [actions.assign]: beginningWith('assign_'),
  [actions.remove]: beginningWith('remove_'),
  [actions.mail]: ['email'],
  [actions.webhook]: ['webhook'],
  [actions.passwords]: ['passwords'],
  [actions.trash]: [],
  [actions.remoteOcr]: [],
  [actions.suggestions]: beginningWith('ai_'),
};
export const actionFields = (type: ActionType): readonly (keyof Action)[] => ofActions[type];

const pairsOf = (values: Record<string, unknown> | null): Pair[] =>
  Object.entries(values ?? {}).map(([name, value]) => ({
    name,
    value: String(value ?? ''),
    ...(typeof value === 'number' || typeof value === 'boolean' ? { original: value } : {}),
  }));

/** Header values belong to the previous address. Keep the names as a reminder to enter new values. */
export function atAddress(webhook: Webhook, url: string): Webhook {
  if (webhook.url.trim() === url.trim()) return { ...webhook, url };
  const headers = webhook.headers.map(({ name }) => ({ name, value: '', needsValue: true }));
  return { ...webhook, url, headers };
}

/** Leave unseen values in place unless their field was explicitly removed. */
export function withCustomFields(one: Action, ids: number[]) {
  const values = { ...one.assign_custom_fields_values };
  for (const id of one.assign_custom_fields) {
    if (!ids.includes(id)) delete values[id];
  }
  return { assign_custom_fields: ids, assign_custom_fields_values: values };
}

/** The stored value keeps its type, for example a number, as long as nobody changes its text. */
const valuesOf = (pairs: readonly Pair[]) =>
  Object.fromEntries(
    pairs
      .map(({ name, value, original }) => ({ name: name.trim(), value, original }))
      .filter(({ name }) => name)
      .map(({ name, value, original }) => [
        name,
        original !== undefined && String(original) === value ? original : value,
      ]),
  );

function triggerOf(stored: StoredTrigger, key: number): Trigger {
  const { type, schedule_date_field, ...others } = stored;
  return {
    ...others,
    key,
    type: type as TriggerType,
    schedule_date_field: schedule_date_field as Trigger['schedule_date_field'],
    filter_filename: stored.filter_filename ?? '',
    filter_path: stored.filter_path ?? '',
    filter_custom_field_query: stored.filter_custom_field_query ?? '',
  };
}

function actionOf(stored: StoredAction, key: number): Action {
  const { email, webhook } = stored;
  return {
    ...stored,
    key,
    type: stored.type as ActionType,
    assign_title: stored.assign_title ?? '',
    assign_custom_fields_values: stored.assign_custom_fields_values ?? {},
    passwords: (stored.passwords ?? []).join('\n'),
    ai_suggestion_fields: stored.ai_suggestion_fields ?? [],
    email: email
      ? { subject: email.subject, body: email.body, to: email.to, include_document: email.include_document }
      : firstEmail,
    webhook: webhook
      ? {
          url: webhook.url,
          use_params: webhook.use_params,
          as_json: webhook.as_json,
          params: pairsOf(webhook.params),
          body: webhook.body ?? '',
          headers: pairsOf(webhook.headers),
          include_document: webhook.include_document,
        }
      : firstWebhook,
  };
}

/** A stored entry has its ID as the key, so it is the same one after each answer of the server. */
export const workflowFieldsOf = (stored: Workflow): WorkflowFields => ({
  name: stored.name,
  order: stored.order,
  enabled: stored.enabled,
  triggers: { entries: stored.triggers.map((one) => triggerOf(one, one.id)) },
  actions: { entries: stored.actions.map((one) => actionOf(one, one.id)) },
});

/** The same entries for a new workflow. Without their IDs, the server makes new ones and leaves the old ones alone. */
export function copyOf(stored: Workflow, name: string): WorkflowFields {
  const fields = workflowFieldsOf(stored);
  const asNew = <One extends Entry>({ id: _id, ...one }: One, index: number) => ({ ...one, key: -1 - index });
  return {
    ...fields,
    name,
    triggers: { entries: fields.triggers.entries.map((one, index) => asNew(one, index) as Trigger) },
    actions: { entries: fields.actions.entries.map((one, index) => asNew(one, index) as Action) },
  };
}

/** Keys of new entries are below zero, and IDs are above it. */
export const nextKey = (entries: readonly Entry[]): number =>
  Math.min(0, ...entries.map(({ key }) => key)) - 1;

const isEqual = (one: unknown, other: unknown) => JSON.stringify(one) === JSON.stringify(other);

/** Editing a webhook must not require approval of a paused mail action. */
export function mailChanged(entries: readonly Action[], stored: Workflow): boolean {
  const before = workflowFieldsOf(stored).actions.entries;
  return entries.some((one) => {
    if (one.type !== actions.mail) return false;
    const old = before.find((entry) => entry.id === one.id && entry.type === actions.mail);
    return !old || !isEqual(one.email, old.email);
  });
}

/** The fields of the type that differ from the stored ones. A new entry sends all of them. */
function changed<One extends Entry>(
  one: One,
  stored: One | undefined,
  names: readonly (keyof One)[],
): (keyof One)[] {
  return names.filter((name) => !stored || !isEqual(one[name], stored[name]));
}

function sentTrigger(one: Trigger, stored: Trigger | undefined): SentTrigger {
  const names = changed(one, stored, triggerFields(one.type)).filter(
    // For the server, a mail rule that is null itself means every file. Only its absence means that nobody asked.
    (name) => name !== 'filter_mailrule' || one.filter_mailrule !== null || stored,
  );
  const values = names.map((name) => {
    const { [name]: value } = one;
    if (['filter_filename', 'filter_path', 'filter_custom_field_query'].includes(name))
      return [name, String(value).trim() || null];
    return [name, value];
  });
  return { ...(one.id !== undefined && { id: one.id }), type: one.type, ...Object.fromEntries(values) };
}

function sentAction(one: Action, stored: Action | undefined, review: WorkflowFields['actions']): SentAction {
  const confirm = one.type === actions.webhook && (review.approveWebhooks || stored?.type !== one.type);
  const values = changed(one, confirm ? undefined : stored, actionFields(one.type)).map((name) => {
    if (name === 'assign_title') return [name, one.assign_title.trim() || null];
    if (name === 'passwords') return [name, passwordsIn(one.passwords)];
    if (name === 'webhook') {
      const { params, headers, body, ...others } = one.webhook;
      return [
        name,
        {
          ...others,
          url: one.webhook.url.trim(),
          body: body || null,
          params: valuesOf(params),
          headers: valuesOf(headers),
        },
      ];
    }
    return [name, one[name]];
  });
  return {
    ...(one.id !== undefined && { id: one.id }),
    type: one.type,
    ...Object.fromEntries(values),
    ...(review.approveMail && one.type === actions.mail && { email: one.email }),
  };
}

/** One password in each line. Spaces can belong to a password. */
export const passwordsIn = (lines: string): string[] => lines.split('\n').filter((line) => line !== '');

/** What a request has. The lists are complete, and each entry of them has only what is new. */
export function sentOf(
  { triggers, actions, ...others }: Partial<WorkflowFields>,
  stored?: Workflow,
): Partial<SentWorkflow> {
  const before = stored && workflowFieldsOf(stored);
  const find = <One extends Entry>(list: readonly One[] | undefined, id: number | undefined) =>
    id === undefined ? undefined : list?.find((one) => one.id === id);
  return {
    ...(others.name !== undefined && { name: others.name }),
    ...(typeof others.order === 'number' && { order: others.order }),
    ...(others.enabled !== undefined && { enabled: others.enabled }),
    ...(triggers && {
      triggers: triggers.entries.map((one) => sentTrigger(one, find(before?.triggers.entries, one.id))),
    }),
    ...(actions && {
      ...(actions.approveWebhooks && { approve_webhooks: true }),
      actions: actions.entries.map((one) => sentAction(one, find(before?.actions.entries, one.id), actions)),
    }),
  };
}

/** Why an entry cannot be saved, by the name of its field. */
export type Problems<Name extends string> = Partial<Record<Name, 'missing' | 'filter'>>;

export function problemsOfTrigger(one: Trigger): Problems<keyof Trigger> {
  if (one.type === triggers.started) {
    const hasFilter =
      !!one.filter_filename.trim() || !!one.filter_path.trim() || one.filter_mailrule !== null;
    return hasFilter ? {} : { filter_filename: 'filter' };
  }
  const isScheduled = one.type === triggers.scheduled;
  return {
    ...(one.matching_algorithm > 0 && !one.match.trim() && { match: 'missing' as const }),
    ...(isScheduled && one.schedule_offset_days === null && { schedule_offset_days: 'missing' as const }),
    ...(isScheduled &&
      one.schedule_is_recurring &&
      !one.schedule_recurring_interval_days && { schedule_recurring_interval_days: 'missing' as const }),
    ...(isScheduled &&
      one.schedule_date_field === 'custom_field' &&
      one.schedule_date_custom_field === null && { schedule_date_custom_field: 'missing' as const }),
  };
}

/** The lines without a name, and those whose name stands above them already. */
export const wrongPairs = (
  pairs: readonly Pair[],
  ignoresCase: boolean,
): Map<number, 'missing' | 'double' | 'value'> => {
  const names = pairs.map(({ name }) => (ignoresCase ? name.trim().toLowerCase() : name.trim()));
  return new Map(
    names.flatMap((name, index): [number, 'missing' | 'double' | 'value'][] => {
      // An empty line at the end is only the place for the next one.
      if (!name) return pairs[index]?.value ? [[index, 'missing']] : [];
      if (pairs[index]?.needsValue && !pairs[index]?.value) return [[index, 'value']];
      return names.indexOf(name) < index ? [[index, 'double']] : [];
    }),
  );
};

export type ActionProblem = keyof Action | keyof Email | 'url' | 'params' | 'headers';

export function problemsOfAction(one: Action): Problems<ActionProblem> {
  const { email, webhook } = one;
  switch (one.type) {
    case actions.mail:
      return {
        ...(!email.to.trim() && { to: 'missing' as const }),
        ...(!email.subject.trim() && { subject: 'missing' as const }),
        ...(!email.body.trim() && { body: 'missing' as const }),
      };
    case actions.webhook:
      return {
        ...(!webhook.url.trim() && { url: 'missing' as const }),
        ...(webhook.use_params && wrongPairs(webhook.params, false).size && { params: 'missing' as const }),
        ...(wrongPairs(webhook.headers, true).size && { headers: 'missing' as const }),
      };
    case actions.passwords:
      return passwordsIn(one.passwords).length ? {} : { passwords: 'missing' };
    case actions.suggestions:
      return one.ai_suggestion_fields.length ? {} : { ai_suggestion_fields: 'missing' };
    default:
      return {};
  }
}

/** The filters that name an object of each kind. */
const filters = {
  tags: ['filter_has_tags', 'filter_has_all_tags', 'filter_has_not_tags'],
  correspondents: [
    'filter_has_correspondent',
    'filter_has_any_correspondents',
    'filter_has_not_correspondents',
  ],
  document_types: [
    'filter_has_document_type',
    'filter_has_any_document_types',
    'filter_has_not_document_types',
  ],
  storage_paths: ['filter_has_storage_path', 'filter_has_any_storage_paths', 'filter_has_not_storage_paths'],
  mail_rules: ['filter_mailrule'],
  custom_fields: ['schedule_date_custom_field'],
} as const satisfies Record<string, (keyof StoredTrigger)[]>;

export type FilterKind = keyof typeof filters;

/** The enabled workflows with one of these objects in a filter. The server turns them off when it goes away. */
export const workflowsWith = (
  workflows: readonly Workflow[],
  kind: FilterKind,
  ids: readonly number[],
): Workflow[] =>
  workflows.filter(
    ({ enabled, triggers }) =>
      enabled &&
      triggers.some((trigger) =>
        filters[kind].some((name) => [trigger[name]].flat().some((id) => id !== null && ids.includes(id))),
      ),
  );

/** Whether every document at one of these events goes to the trash, because no filter leaves any of them out. */
export const trashesAll = ({
  triggers: when,
  actions: then,
}: {
  triggers: readonly Pick<Trigger, 'type' | 'matching_algorithm' | 'filter_filename' | Condition>[];
  actions: readonly Pick<Action, 'type'>[];
}): boolean =>
  then.some(({ type }) => type === actions.trash) &&
  when.some(
    (one) =>
      one.type !== triggers.started &&
      one.matching_algorithm === 0 &&
      !one.filter_filename.trim() &&
      conditionNames.every((name) => {
        const { [name]: value } = one;
        return (
          value === null ||
          (typeof value === 'string' && !value.trim()) ||
          (Array.isArray(value) && value.length === 0)
        );
      }),
  );

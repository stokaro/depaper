/** The rules of the form for a mail rule, without the page. */

import type { MailRule, RuleChange } from './requests.ts';

/** The numbers are the ones of the API. */
export const scopes = { files: 1, mail: 2, both: 3 } as const;
export const actions = { delete: 1, move: 2, read: 3, flag: 4, keyword: 5 } as const;
export const correspondents = { none: 1, address: 2, name: 3, fixed: 4 } as const;

export type Scope = (typeof scopes)[keyof typeof scopes];
export type MailAction = (typeof actions)[keyof typeof actions];
export type CorrespondentFrom = (typeof correspondents)[keyof typeof correspondents];
export type AttachmentType = 1 | 2;
export type PdfLayout = 0 | 1 | 2 | 3 | 4;
export type TitleFrom = 1 | 2 | 3;

/** The names are the ones of the API. A text that the server can lack is empty here. */
export interface RuleFields {
  name: string;
  account: number | null;
  enabled: boolean;
  order: number | null;
  stop_processing: boolean;
  folder: string;
  maximum_age: number | null;
  filter_from: string;
  filter_to: string;
  filter_subject: string;
  filter_body: string;
  consumption_scope: Scope;
  attachment_type: AttachmentType;
  pdf_layout: PdfLayout;
  filter_attachment_filename_include: string;
  filter_attachment_filename_exclude: string;
  action: MailAction;
  action_parameter: string;
  assign_title_from: TitleFrom;
  assign_tags: number[];
  assign_document_type: number | null;
  assign_correspondent_from: CorrespondentFrom;
  assign_correspondent: number | null;
  assign_owner_from_rule: boolean;
}

/** A new rule can be saved as soon as it has a name and an account. */
export const firstRule: RuleFields = {
  name: '',
  account: null,
  enabled: true,
  order: 0,
  stop_processing: false,
  folder: 'INBOX',
  maximum_age: 30,
  filter_from: '',
  filter_to: '',
  filter_subject: '',
  filter_body: '',
  consumption_scope: scopes.files,
  attachment_type: 1,
  pdf_layout: 0,
  filter_attachment_filename_include: '',
  filter_attachment_filename_exclude: '',
  action: actions.read,
  action_parameter: '',
  assign_title_from: 1,
  assign_tags: [],
  assign_document_type: null,
  assign_correspondent_from: correspondents.none,
  assign_correspondent: null,
  assign_owner_from_rule: true,
};

export const ruleFieldsOf = (rule: MailRule): RuleFields => ({
  name: rule.name,
  account: rule.account,
  enabled: rule.enabled,
  order: rule.order,
  stop_processing: rule.stop_processing,
  folder: rule.folder,
  maximum_age: rule.maximum_age,
  filter_from: rule.filter_from ?? '',
  filter_to: rule.filter_to ?? '',
  filter_subject: rule.filter_subject ?? '',
  filter_body: rule.filter_body ?? '',
  consumption_scope: rule.consumption_scope as Scope,
  attachment_type: rule.attachment_type as AttachmentType,
  pdf_layout: rule.pdf_layout as PdfLayout,
  filter_attachment_filename_include: rule.filter_attachment_filename_include ?? '',
  filter_attachment_filename_exclude: rule.filter_attachment_filename_exclude ?? '',
  action: rule.action as MailAction,
  action_parameter: rule.action_parameter ?? '',
  assign_title_from: rule.assign_title_from as TitleFrom,
  assign_tags: rule.assign_tags,
  assign_document_type: rule.assign_document_type,
  assign_correspondent_from: rule.assign_correspondent_from as CorrespondentFrom,
  assign_correspondent: rule.assign_correspondent,
  assign_owner_from_rule: rule.assign_owner_from_rule,
});

export const takesFiles = (scope: Scope): boolean => scope !== scopes.mail;
export const takesMail = (scope: Scope): boolean => scope !== scopes.files;

/** Moving needs a folder, and marking a keyword. */
export const hasTarget = (action: MailAction): boolean =>
  action === actions.move || action === actions.keyword;

const conditions = ['filter_from', 'filter_to', 'filter_subject', 'filter_body'] as const;

/** Whether the rule takes every mail of its folder and then deletes or moves it. */
export const emptiesFolder = (rule: RuleFields): boolean =>
  (rule.action === actions.delete || rule.action === actions.move) &&
  conditions.every((name) => !rule[name].trim());

/** What a rule that is on takes out of its folder. With the files alone, the mails without one stay. */
export function emptyingOf(rule: RuleFields): string {
  if (!rule.enabled || !emptiesFolder(rule)) return 'nothing';
  return JSON.stringify([
    rule.account,
    rule.folder,
    rule.maximum_age,
    rule.action,
    rule.action_parameter,
    rule.consumption_scope,
    rule.attachment_type,
    rule.filter_attachment_filename_include,
    rule.filter_attachment_filename_exclude,
  ]);
}

export type MissingField = 'account' | 'order' | 'maximum_age' | 'action_parameter' | 'assign_correspondent';

/** What a user has to fill in before the server can take the rule. */
export const missingIn = (rule: RuleFields): MissingField[] => [
  ...(rule.account === null ? (['account'] as const) : []),
  ...(rule.order === null ? (['order'] as const) : []),
  ...(rule.maximum_age === null ? (['maximum_age'] as const) : []),
  ...(hasTarget(rule.action) && !rule.action_parameter.trim() ? (['action_parameter'] as const) : []),
  ...(rule.assign_correspondent_from === correspondents.fixed && rule.assign_correspondent === null
    ? (['assign_correspondent'] as const)
    : []),
];

const optional = [
  ...conditions,
  'filter_attachment_filename_include',
  'filter_attachment_filename_exclude',
  'action_parameter',
] as const;

/**
 * What the server gets. An empty text means that there is no such condition. The actions that need a folder or a
 * keyword must have it in the same request, also when only the action has changed.
 */
export function ruleChange(changes: Partial<RuleFields>, all: RuleFields): RuleChange {
  const { account, order, maximum_age, ...others } = changes;
  const texts = Object.fromEntries(
    optional.flatMap((name) => {
      const { [name]: value } = changes;
      return value === undefined ? [] : [[name, value.trim() || null]];
    }),
  );
  return {
    ...others,
    ...(typeof account === 'number' && { account }),
    ...(typeof order === 'number' && { order }),
    ...(typeof maximum_age === 'number' && { maximum_age }),
    ...texts,
    ...(changes.action !== undefined &&
      hasTarget(changes.action) && { action_parameter: all.action_parameter.trim() }),
  };
}

/** The server has this year for a mail without a date. The offset of that year can be an odd one. */
export const hasNoDate = (received: string): boolean => received.startsWith('1900-01-01');

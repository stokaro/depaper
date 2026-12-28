import type { Language } from '../text/catalog.ts';

/** The types of the tasks in the API, in the order of the menu. */
export const taskTypes = [
  'consume_file',
  'mail_fetch',
  'bulk_update',
  'bulk_delete',
  'bulk_restore',
  'reprocess_document',
  'apply_ai_suggestions',
  'build_share_link',
  'check_workflows',
  'empty_trash',
  'sanity_check',
  'train_classifier',
  'llm_index',
] as const;

/** What starts a task. */
export const taskSources = [
  'web_ui',
  'api_upload',
  'folder_consume',
  'email_consume',
  'scheduled',
  'manual',
  'system',
] as const;

const operations = [
  'set_correspondent',
  'set_document_type',
  'set_storage_path',
  'add_tag',
  'remove_tag',
  'modify_tags',
  'modify_custom_fields',
  'set_permissions',
  'run_workflow',
  'delete',
  'reprocess',
  'rotate',
  'merge',
  'edit_pdf',
  'split',
  'delete_pages',
  'remove_password',
] as const;

const states = ['pending', 'started', 'success', 'failure', 'revoked'] as const;

/** Another version of the server can know more names. The page then shows the one that it gets. */
const knownIn = <Name extends string>(names: readonly Name[], given: string): Name | 'other' =>
  names.find((name) => name === given) ?? 'other';

type Words = Pick<Language, 'text'>;

export const typeText = ({ text }: Words, type: string, name = type): string =>
  text('task-type', { type: knownIn(taskTypes, type), name });

export const sourceText = ({ text }: Words, source: string, name = source): string =>
  text('task-source', { source: knownIn(taskSources, source), name });

export const operationText = ({ text }: Words, operation: string): string =>
  text('task-operation', { operation: knownIn(operations, operation), name: operation });

export const statusText = ({ text }: Words, status: string, name = status): string =>
  text('task-status', { status: knownIn(states, status), name });

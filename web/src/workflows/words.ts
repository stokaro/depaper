import type { PlainMessageId } from '../text/catalog.ts';
import type { ActionType, TriggerType } from './workflow.ts';

/** The names of the types. The list needs them without the fields of the editor. */

export const triggerNames = {
  1: 'workflow-started',
  2: 'workflow-added',
  3: 'workflow-updated',
  4: 'workflow-scheduled',
  5: 'workflow-manual',
} as const satisfies Record<TriggerType, PlainMessageId>;

export const actionNames = {
  1: 'workflow-assign',
  2: 'workflow-remove',
  3: 'workflow-mail',
  4: 'workflow-webhook',
  5: 'workflow-passwords',
  6: 'workflow-trash',
  7: 'workflow-ocr',
  8: 'workflow-suggestions',
} as const satisfies Record<ActionType, PlainMessageId>;

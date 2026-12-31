import type { Myself } from '../api/client.ts';
import type { PartName } from './requests.ts';
import { type ActionType, actions, type Trigger, triggers } from './workflow.ts';

/** Which types run, and which ones the editor offers. The server knows both. */

type Settings = Myself['settings'];

/** The value below this name, if there is one. The settings of a server have no fixed form. */
const inside = (value: unknown, name: string): unknown =>
  value && typeof value === 'object' ? (value as Record<string, unknown>)[name] : undefined;

/** Without the list of the server, nobody knows, so nothing gets a sign. */
export function isRunning(
  settings: Settings,
  part: PartName,
  type: number,
  when?: Parts['triggers'],
): boolean {
  if (part === 'actions' && type === actions.mail && settings.email_enabled === false) return false;
  if (part === 'actions' && type === actions.remoteOcr) {
    if (inside(settings.remote_ocr, 'configured') !== true) return false;
    if (when && !when.some((entry) => entry.type === triggers.started)) return false;
  }
  const known = inside(settings.workflow_parts, part);
  return !Array.isArray(known) || known.includes(type);
}

export type Running = 'all' | 'some' | 'none';

interface Parts {
  id?: number | undefined;
  mail_needs_review?: boolean;
  webhook_needs_review?: boolean;
  triggers: readonly { type: number }[];
  actions: readonly { type: number }[];
}

export function suggestionNotice(settings: Settings, parts: Parts) {
  if (!parts.actions.some(({ type }) => type === actions.suggestions)) return undefined;
  const approved = inside(settings.workflow_parts, 'approved_suggestions');
  if (!Array.isArray(approved)) return undefined;
  if (!parts.triggers.some(({ type }) => type !== triggers.started)) return 'workflow-suggestions-start';
  return approved.includes(parts.id) ? undefined : 'workflow-suggestions-paused';
}

function runsAction(settings: Settings, parts: Parts, type: number) {
  if (type === actions.suggestions && suggestionNotice(settings, parts)) return false;
  if (type === actions.mail && parts.mail_needs_review) return false;
  if (type === actions.webhook && parts.webhook_needs_review) return false;
  return isRunning(settings, 'actions', type, parts.triggers);
}

function skipsReading(settings: Settings, parts: Parts) {
  return (
    parts.actions.some(({ type }) => type === actions.remoteOcr) &&
    parts.triggers.some(({ type }) => type !== triggers.started && isRunning(settings, 'triggers', type))
  );
}

export function trashNotice(settings: Settings, parts: Parts) {
  if (!parts.actions.some(({ type }) => type === actions.trash)) return undefined;
  if (skipsReading(settings, parts)) return 'workflow-trash-waits';
  if (
    parts.actions.some(
      ({ type }) =>
        !(
          type === actions.suggestions && suggestionNotice(settings, parts) === 'workflow-suggestions-start'
        ) && !runsAction(settings, parts, type),
    )
  )
    return 'workflow-trash-waits';
  if (!parts.triggers.some(({ type }) => type === triggers.started)) return undefined;
  if (inside(settings.workflow_parts, 'skip_at_start') !== true) return 'workflow-trash-at-start';
  const attachment = parts.actions.some((action) => {
    if (action.type === actions.mail) return inside(inside(action, 'email'), 'include_document') === true;
    const hook = inside(action, 'webhook');
    return (
      action.type === actions.webhook &&
      inside(hook, 'include_document') === true &&
      inside(hook, 'use_params') === true
    );
  });
  return attachment ? 'workflow-skip-needs-document' : 'workflow-skip-import';
}

/**
 * How much of a workflow Depaper runs. "Move to trash" waits for the other actions: somebody who sends a document
 * away and then removes it would only lose it.
 */
export function runningOf(settings: Settings, parts: Parts): Running {
  const starts = parts.triggers.filter(({ type }) => isRunning(settings, 'triggers', type));
  const runs = parts.actions.filter(({ type }) => runsAction(settings, parts, type));
  const notice = trashNotice(settings, parts);
  if (
    (!notice || notice === 'workflow-skip-import') &&
    !skipsReading(settings, parts) &&
    starts.length === parts.triggers.length &&
    runs.length === parts.actions.length
  )
    return 'all';
  if (starts.length === 0) return 'none';
  const canTrash =
    notice !== 'workflow-trash-waits' &&
    starts.some(({ type }) => type !== triggers.started || notice === 'workflow-skip-import');
  return runs.some(({ type }) => type !== actions.trash || canTrash) ? 'some' : 'none';
}

/** The types for a new action. Some need a service, or a trigger that fits. */
export function offeredActions(settings: Settings, when: readonly Pick<Trigger, 'type'>[]): ActionType[] {
  const hasOther = when.some(({ type }) => type !== triggers.started);
  const isOffered: Partial<Record<ActionType, boolean>> = {
    [actions.mail]: settings.email_enabled === true,
    [actions.remoteOcr]: isRunning(settings, 'actions', actions.remoteOcr, when),
    [actions.suggestions]:
      (Array.isArray(inside(settings.workflow_parts, 'approved_suggestions')) ||
        settings.ai_enabled === true) &&
      hasOther &&
      isRunning(settings, 'actions', actions.suggestions),
  };
  return Object.values(actions).filter((type) => isOffered[type] ?? true);
}

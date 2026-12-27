import type { PlainMessageId, Translate } from '../text/catalog.ts';
import { actions, emptiesFolder, type MailAction, type RuleFields, takesMail } from './rule.ts';

/** What happens to a mail after its import. The list and the dialog say it with the same words. */
export const actionNames = {
  1: 'mail-action-delete',
  2: 'mail-action-move',
  3: 'mail-action-read',
  4: 'mail-action-flag',
  5: 'mail-action-keyword',
} as const satisfies Record<MailAction, PlainMessageId>;

/**
 * The warning for a rule that takes all mails out of its folder. With the files alone, a mail without one stays. With
 * the mail itself, every mail goes.
 */
export function emptyingWords(text: Translate, rule: RuleFields): string | undefined {
  if (!emptiesFolder(rule)) return undefined;
  const isDeletion = rule.action === actions.delete;
  const { folder } = rule;
  if (!takesMail(rule.consumption_scope))
    return text(isDeletion ? 'mail-deletes-all' : 'mail-moves-all', { folder });
  return text(isDeletion ? 'mail-deletes-every' : 'mail-moves-every', {
    folder,
    days: rule.maximum_age ?? 0,
  });
}

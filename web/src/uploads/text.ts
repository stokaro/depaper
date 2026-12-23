import type { Language, MessageId } from '../text/catalog.ts';
import type { Outcome, Reason } from './outcome.ts';

const reasons = {
  duplicate: 'upload-duplicate',
  'duplicate-in-trash': 'upload-duplicate-in-trash',
  said: 'upload-refused',
  'too-large': 'upload-too-large',
  forbidden: 'upload-forbidden',
  lost: 'upload-lost',
  incomplete: 'upload-incomplete',
  busy: 'failure-busy',
  unreadable: 'upload-unreadable',
  broken: 'upload-broken',
} as const satisfies Record<Reason, MessageId>;

/** What came out, in one text. The words of the server are in English. */
export function outcomeText({ text }: Pick<Language, 'text'>, outcome: Outcome): string | undefined {
  if (outcome.kind === 'refused') return outcome.words ?? text(reasons[outcome.reason]);
  return outcome.isCopy ? text('upload-copy') : outcome.words;
}

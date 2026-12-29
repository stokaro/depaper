import type { Language, MessageId } from '../text/catalog.ts';
import type { Kept, Outcome, Reason } from './outcome.ts';

const reasons = {
  duplicate: 'upload-duplicate',
  'duplicate-in-trash': 'upload-duplicate-in-trash',
  said: 'upload-refused',
  'number-taken': 'upload-number-taken',
  'number-in-trash': 'upload-number-in-trash',
  'number-out-of-range': 'upload-number-out-of-range',
  unsupported: 'upload-unsupported',
  gone: 'upload-gone',
  'no-first-script': 'upload-no-first-script',
  'first-script': 'upload-first-script',
  'no-last-script': 'upload-no-last-script',
  'last-script': 'upload-last-script',
  'too-large': 'upload-too-large',
  forbidden: 'upload-forbidden',
  lost: 'upload-lost',
  incomplete: 'upload-incomplete',
  busy: 'failure-busy',
  unreadable: 'upload-unreadable',
  broken: 'upload-broken',
} as const satisfies Record<Reason, MessageId>;

const keptReasons = {
  other_version: 'kept-other-version',
  no_right: 'kept-no-right',
} as const satisfies Record<string, MessageId>;

/** Why each old document is still there, one sentence for each. */
export function keptLines({ text }: Pick<Language, 'text'>, { count, named }: Kept): string[] {
  const lines = named.map(({ id, title, reason }) =>
    text(
      Object.hasOwn(keptReasons, reason)
        ? keptReasons[reason as keyof typeof keptReasons]
        : 'kept-other-document',
      { name: title || text('untitled', { id: String(id) }) },
    ),
  );
  const rest = count - named.length;
  return rest > 0 ? [...lines, text('kept-more', { count: rest })] : lines;
}

/** What came out, in one text. The words of the server are in English. */
export function outcomeText({ text }: Pick<Language, 'text'>, outcome: Outcome): string | undefined {
  if (outcome.kind === 'refused') return outcome.words ?? text(reasons[outcome.reason]);
  return outcome.isCopy ? text('upload-copy') : outcome.words;
}

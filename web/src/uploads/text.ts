import type { Language, MessageId } from '../text/catalog.ts';
import type { Kept, Outcome, Reason } from './outcome.ts';
import type { Upload } from './store.ts';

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

const steps = {
  new_file: 'upload-step-new-file',
  parsing_document: 'upload-step-parsing-document',
  generating_thumbnail: 'upload-step-generating-thumbnail',
  parse_date: 'upload-step-parse-date',
  save_document: 'upload-step-save-document',
  finished: 'upload-step-finished',
} as const satisfies Record<string, MessageId>;

const isStep = (code = ''): code is keyof typeof steps => Object.hasOwn(steps, code);

/** What the server does with the file, as exactly as this page knows it. */
export function workText({ text }: Pick<Language, 'text'>, { progress }: Upload): string {
  const code = progress?.code;
  if (isStep(code)) return text(steps[code]);
  // The reason comes with the next answer of the server.
  return text(progress?.isEnd ? 'upload-step-failed' : 'upload-step-working');
}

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

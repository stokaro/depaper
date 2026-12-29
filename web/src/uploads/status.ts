import type { Language, MessageId } from '../text/catalog.ts';
import type { Step, Upload } from './store.ts';

export const stepTexts = {
  queued: 'upload-step-queued',
  sending: 'upload-step-sending',
  interrupted: 'upload-step-interrupted',
  waiting: 'upload-step-waiting',
  'handed-over': 'upload-step-handed-over',
  done: 'upload-step-done',
  failed: 'upload-step-failed',
} as const satisfies Record<Exclude<Step, 'working'>, MessageId>;

/** The transfer is the first fifth of the way, and the work of the server is the rest. */
export const progressOf = ({ sent, progress }: Upload) => sent * 20 + (progress?.part ?? 0) * 80;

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

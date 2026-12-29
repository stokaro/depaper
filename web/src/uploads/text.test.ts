import { expect, test } from 'vitest';
import type { Language } from '../text/catalog.ts';
import { workText } from './status.ts';
import type { Upload } from './store.ts';
import { keptLines } from './text.ts';

const textOf = (code?: string, isEnd = false) => {
  const upload = { id: 1, name: 'a', step: 'working', sent: 1, canRepeat: false } as const;
  const progress = code === undefined ? undefined : { taskId: 'task-1', code, part: 0.5, isEnd };
  return workText({ text: ((id: string) => id) as Language['text'] }, { ...upload, progress } as Upload);
};

test('a step has its own words', () => {
  expect(textOf('parsing_document')).toBe('upload-step-parsing-document');
  expect(textOf('finished', true)).toBe('upload-step-finished');
});

test('a step that this page does not know is work', () => {
  expect(textOf()).toBe('upload-step-working');
  expect(textOf('from_the_future')).toBe('upload-step-working');
});

test('a failure is not work any more, also before its reason is here', () => {
  expect(textOf('failed', true)).toBe('upload-step-failed');
  expect(textOf('document_already_exists', true)).toBe('upload-step-failed');
});

test('each old document that stays has its reason, and a long list ends with a number', () => {
  const text = ((id: string, values: object) => [id, ...Object.values(values)].join(' ')) as Language['text'];
  const named = [
    { id: 1, title: 'Bill', reason: 'other_version' },
    { id: 2, title: '', reason: 'no_right' },
    { id: 3, title: 'Letter', reason: 'from_the_future' },
  ];
  expect(keptLines({ text }, { count: 9, named })).toEqual([
    'kept-other-version Bill',
    'kept-no-right untitled 2',
    'kept-other-document Letter',
    'kept-more 6',
  ]);
});

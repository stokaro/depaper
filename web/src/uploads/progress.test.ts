import { expect, test } from 'vitest';
import { progressFrom, reasonOf } from './progress.ts';

const data = {
  filename: 'a.pdf',
  task_id: 'task-1',
  current_progress: 20,
  max_progress: 100,
  status: 'WORKING',
  message: 'parsing_document',
  document_id: null,
  owner_id: 3,
  users_can_view: [],
  groups_can_view: [],
};

test('reads a step', () => {
  expect(progressFrom({ type: 'status_update', data })).toEqual({
    progress: { taskId: 'task-1', code: 'parsing_document', part: 0.2, isEnd: false },
    owner: 3,
    hasDocument: false,
  });
});

test('reads the end', () => {
  const done = { ...data, status: 'SUCCESS', message: 'finished', current_progress: 100, document_id: 5 };
  const heard = progressFrom({ type: 'status_update', data: { ...done, owner_id: null } });
  expect(heard).toMatchObject({ progress: { part: 1, isEnd: true }, owner: null, hasDocument: true });
  // For example the first half of a scan that waits for the back sides.
  const waits = progressFrom({ type: 'status_update', data: { ...done, document_id: null } });
  expect(waits).toMatchObject({ progress: { isEnd: true }, hasDocument: false });
  const failed = { ...data, status: 'FAILED', message: 'unsupported_type' };
  expect(progressFrom({ type: 'status_update', data: failed })).toMatchObject({
    progress: { isEnd: true },
    hasDocument: false,
  });
});

test('leaves other messages out', () => {
  expect(progressFrom({ type: 'heartbeat' })).toBeUndefined();
  expect(progressFrom({ type: 'document_updated', data: { document_id: 1 } })).toBeUndefined();
});

test('knows the names of the reasons', () => {
  expect(reasonOf('unsupported_type')).toBe('unsupported');
  expect(reasonOf('failed')).toBeUndefined();
});

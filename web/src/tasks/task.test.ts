import { describe, expect, it } from 'vitest';
import type { Task } from './requests.ts';
import { canGo, factsOf, formatted, hasFailed, numbersOf } from './task.ts';

const task = (rest: Partial<Task>): Task => ({
  id: 1,
  task_id: 'a',
  task_type: 'consume_file',
  task_type_display: 'Consume File',
  trigger_source: 'web_ui',
  trigger_source_display: 'Web UI',
  status: 'success',
  status_display: 'Success',
  date_created: '2026-01-01T00:00:00Z',
  date_started: null,
  date_done: null,
  duration_seconds: null,
  wait_time_seconds: null,
  input_data: {},
  result_data: null,
  related_document_ids: [],
  acknowledged: false,
  owner: null,
  ...rest,
});

describe('a task', () => {
  it('of an import leads to the new document, and names what is missing', () => {
    const missing = ['The deleted text is left out.', 'One comment is left out.'];
    const facts = factsOf(
      task({
        input_data: { filename: 'a.docx' },
        related_document_ids: [7],
        result_data: { document_id: 7, missing },
      }),
    );
    expect(facts).toMatchObject({
      file: 'a.docx',
      document: { id: 7, isNew: true },
      older: undefined,
      missing,
    });
  });

  it('of a file that is there leads to its document, but not into the trash', () => {
    const copy = (duplicate_in_trash: boolean, related_document_ids: number[]) =>
      factsOf(
        task({
          status: 'failure',
          related_document_ids,
          result_data: { duplicate_of: 5, duplicate_in_trash, error_message: 'It is there.' },
        }),
      );
    expect(copy(false, [5])).toMatchObject({
      document: undefined,
      older: { id: 5, isInTrash: false },
      message: 'It is there.',
    });
    expect(copy(true, [5])).toMatchObject({ older: { id: 5, isInTrash: true } });
    // The server hides the number of a document that the user may not see.
    const hidden = task({ status: 'failure', result_data: { error_message: 'It is there.' } });
    expect(factsOf(hidden)).toMatchObject({ document: undefined, older: undefined });
    // Without the setting against copies, the file is a second document.
    const twice = task({ related_document_ids: [9], result_data: { document_id: 9 } });
    expect(factsOf(twice, { id: 5, isInTrash: false })).toMatchObject({
      document: { id: 9, isNew: true },
      older: { id: 5, isInTrash: false },
    });
  });

  it('for many documents has the operation and their number', () => {
    const input_data = { operation: 'modify_tags', document_count: 12 };
    const facts = factsOf(
      task({ task_type: 'bulk_update', input_data, result_data: { reason: 'Too late' } }),
    );
    expect(facts).toMatchObject({ operation: 'modify_tags', documents: 12, message: 'Too late' });
    const again = factsOf(task({ task_type: 'reprocess_document', related_document_ids: [3] }));
    expect(again.document).toEqual({ id: 3, isNew: false });
  });

  it('of another version with values of another form is no error', () => {
    const input_data = { filename: 5, operation: ' ', document_count: '12' };
    const facts = factsOf(task({ input_data, result_data: { missing: 'x', error_message: {} } }));
    expect(facts).toMatchObject({ file: undefined, operation: undefined, documents: undefined });
    expect(facts).toMatchObject({ message: undefined, missing: [] });
  });

  it('can be dismissed only when it has ended, and only once', () => {
    const possible = (['pending', 'started', 'success', 'failure', 'revoked'] as const).filter((status) =>
      canGo({ status, acknowledged: false }),
    );
    expect(possible).toEqual(['success', 'failure', 'revoked']);
    expect(canGo({ status: 'success', acknowledged: true })).toBe(false);
    expect([hasFailed({ status: 'revoked' }), hasFailed({ status: 'started' })]).toEqual([true, false]);
  });
});

it('entries with the same name in the same minute have a number, and the older one the first', () => {
  const file = (id: number, filename: string, second: string) =>
    task({ id, date_created: `2026-01-01T00:0${second}Z`, input_data: { filename } });
  const entries = [
    file(9, 'a.pdf', '1:59'),
    file(8, 'b.pdf', '1:58'),
    file(7, 'a.pdf', '1:00'),
    file(6, 'a.pdf', '0:59'),
    task({ id: 5, date_created: '2026-01-01T00:01:30Z', task_type: 'empty_trash' }),
    task({ id: 4, date_created: '2026-01-01T00:01:20Z', task_type: 'empty_trash' }),
    task({ id: 3, date_created: '2026-01-01T00:01:10Z', task_type: 'train_classifier' }),
  ];
  expect([...numbersOf(entries)]).toEqual([
    [7, 1],
    [9, 2],
    [4, 1],
    [5, 2],
  ]);
});

it('data without content has no text', () => {
  expect([formatted(null), formatted({})]).toEqual([undefined, undefined]);
  expect(formatted({ a: 1 })).toBe('{\n  "a": 1\n}');
});

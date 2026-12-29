import { describe, expect, it } from 'vitest';
import { outcomeOf } from './outcome.ts';
import { taskFrom } from './task.ts';

const answer = (changes: Partial<Parameters<typeof taskFrom>[0]>) => ({
  id: 1,
  task_id: 'a',
  status: 'failure',
  input_data: { filename: 'a.pdf' },
  result_data: null,
  ...changes,
});

describe('a task of the server', () => {
  it('offers the scan on failure or success only with the server flag', async () => {
    const read = async () => undefined;
    const result_data = { scan_original: true, error_message: 'One part failed.' };
    const failed = taskFrom(answer({ result_data }));
    expect(await outcomeOf(failed, read)).toEqual({
      kind: 'refused',
      originalScan: 1,
      reason: 'said',
      words: 'One part failed.',
    });
    const done = taskFrom(answer({ status: 'success', result_data: { scan_original: true } }));
    expect(await outcomeOf(done, read)).toMatchObject({ kind: 'imported', originalScan: 1 });
    const hidden = taskFrom(answer({ result_data: { scan_original: 'false' } }));
    expect(await outcomeOf(hidden, read)).not.toHaveProperty('originalScan');
  });

  it('has the result of the import', () => {
    const result_data = {
      duplicate_of: 5,
      duplicate_in_trash: true,
      error_message: 'It is there.',
      other: 1,
    };
    expect(taskFrom(answer({ result_data }))).toEqual({
      id: 1,
      task_id: 'a',
      status: 'failure',
      input_data: { filename: 'a.pdf' },
      result_data: { duplicate_of: 5, duplicate_in_trash: true, error_message: 'It is there.' },
    });
  });

  it('names what the document does not have from its file', () => {
    const result_data = { document_id: 7, missing: ['The comments are left out.', { kind: 'new' }] };
    const { missing } = taskFrom(answer({ status: 'success', result_data })).result_data;
    expect(missing).toEqual(['The comments are left out.']);
  });

  it('names the old documents that are still there after a join', () => {
    const originals_kept = [{ document_id: 3, reason: 'other_version' }, { reason: 'no_right' }, 'a'];
    const result_data = { document_id: 7, originals_kept };
    const { originals_kept: kept } = taskFrom(answer({ status: 'success', result_data })).result_data;
    expect(kept).toEqual([{ id: 3, reason: 'other_version' }]);
  });

  it('can be without a result, without a name, or have strange values', () => {
    const nothing = { duplicate_in_trash: false };
    expect(taskFrom(answer({ result_data: null })).result_data).toEqual(nothing);
    expect(taskFrom(answer({ input_data: {}, result_data: null })).input_data).toEqual({});
    const strange = { document_id: '7', reason: { a: 1 }, duplicate_in_trash: 'false', missing: 'a' };
    expect(taskFrom(answer({ result_data: strange })).result_data).toEqual(nothing);
  });
});

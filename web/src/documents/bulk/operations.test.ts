import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { type End, Operations, type Surroundings } from './operations.ts';

const ended = (task_id: string, error = '') => ({
  type: 'bulk_operation_status',
  data: { task_id, status: error ? 'failure' : 'success', operation: 'modify_tags', error },
});
const done: End = { isDone: true, error: '' };

function setUp(more: Partial<Surroundings<number>> = {}) {
  /** What the user has seen, in this order. */
  const told: string[] = [];
  const around: Surroundings<number> = {
    isLive: () => true,
    ask: async () => undefined,
    tellWaiting: (count) => {
      told.push(`waits ${count}`);
      return () => told.push(`waits no more ${count}`);
    },
    tellEnd: (count, end) => {
      told.push(end ? `${end.isDone ? 'done' : `failed: ${end.error}`} ${count}` : 'unknown');
    },
    ...more,
  };
  return { told, around, operations: new Operations(() => around) };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

describe('with the live connection', () => {
  it('says only the end of a fast change', async () => {
    const { told, operations } = setUp();
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(400);
    operations.hear(ended('a'));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(told).toEqual(['done 3']);
  });

  it('puts the end in the place of the first notice', async () => {
    const { told, operations } = setUp();
    operations.start('a', 3);
    operations.start('b', 5);
    await vi.advanceTimersByTimeAsync(600);
    operations.hear(ended('b', 'No space'));
    await vi.advanceTimersByTimeAsync(0);
    operations.hear(ended('a'));
    await vi.advanceTimersByTimeAsync(0);
    expect(told).toEqual([
      'waits 3',
      'waits 5',
      'failed: No space 5',
      'waits no more 5',
      'done 3',
      'waits no more 3',
    ]);
  });

  it('keeps an existing waiting notice until the result is ready to show', async () => {
    const { told, operations } = setUp({
      // The page asks the server what the message does not say.
      tellEnd: async (count) => {
        await new Promise((ready) => setTimeout(ready, 30_000));
        told.push(`done ${count}`);
      },
    });
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(500);
    operations.hear(ended('a'));
    await vi.advanceTimersByTimeAsync(29_000);
    expect(told).toEqual(['waits 3']);
    await vi.advanceTimersByTimeAsync(2000);
    expect(told).toEqual(['waits 3', 'done 3', 'waits no more 3']);
  });

  it('does not show a waiting notice when a fast result needs details from another request', async () => {
    const { told, operations } = setUp({
      tellEnd: async (count) => {
        await new Promise((ready) => setTimeout(ready, 1000));
        told.push(`done ${count}`);
      },
    });
    operations.hear(ended('a'));
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(500);
    expect(told).toEqual([]);
    await vi.advanceTimersByTimeAsync(500);
    expect(told).toEqual(['done 3']);
  });

  it('takes a message that comes before the answer', async () => {
    const { told, operations } = setUp();
    operations.hear(ended('a'));
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(told).toEqual(['done 3']);
  });

  it('says nothing about changes of other pages and other messages', () => {
    const { told, operations } = setUp();
    operations.hear(ended('b'));
    operations.hear({ type: 'heartbeat' });
    expect(told).toEqual([]);
  });

  it('asks after a break, and again when the task still runs', async () => {
    const ends = [undefined, done];
    const ask = vi.fn(async () => ends.shift());
    const { told, operations } = setUp({ ask });
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(600);
    expect(ask).not.toHaveBeenCalled();
    operations.change();
    await vi.advanceTimersByTimeAsync(2000);
    expect(ask).toHaveBeenCalledTimes(2);
    expect(told).toContain('done 3');
  });
});

describe('without the live connection', () => {
  const isLive = () => false;

  it('asks with growing pauses until the end', async () => {
    let end: End | undefined;
    const ask = vi.fn(async () => end);
    const { told, operations } = setUp({ isLive, ask });
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(7500);
    expect(ask).toHaveBeenCalledTimes(4);
    end = done;
    await vi.advanceTimersByTimeAsync(8000);
    expect(told).toEqual(['waits 3', 'done 3', 'waits no more 3']);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(ask).toHaveBeenCalledTimes(5);
  });

  it('goes on asking when the server does not answer', async () => {
    const ask = vi.fn().mockRejectedValueOnce(new Error('away')).mockResolvedValue(done);
    const { told, operations } = setUp({ isLive, ask });
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(1500);
    expect(told).toContain('done 3');
  });

  it('does not guess for a user who may not see tasks', async () => {
    const { told, operations } = setUp({ isLive, ask: undefined });
    operations.start('a', 3);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(told).toEqual(['unknown']);
  });
});

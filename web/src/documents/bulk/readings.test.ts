import { afterEach, beforeEach, expect, it, vi } from 'vitest';

vi.mock('../../address.ts', () => ({
  basePath: 'http://localhost/',
  pageAddress: (path: string) => `http://localhost/${path}`,
  apiAddress: (path: string) => `http://localhost${path}`,
  readCookie: () => undefined,
}));

import { linesOfFailures, waitForReadings } from './readings.ts';

/** What the server says about all readings, even the ones of another request. */
let readings: { parent?: string; status: string; id?: number; reason?: string }[];
let asked: URLSearchParams[];

beforeEach(() => {
  vi.useFakeTimers();
  asked = [];
  vi.stubGlobal('fetch', async (request: Request) => {
    const { searchParams: query } = new URL(request.url);
    asked.push(query);
    const wanted = query.getAll('status');
    const found = readings
      .filter(({ parent = 'a' }) => !query.has('parent_task_id') || query.get('parent_task_id') === parent)
      .filter(({ status }) => !query.has('is_complete') || status === 'pending')
      .filter(({ status }) => !wanted.length || wanted.includes(status))
      .map(({ id, reason, status, parent = 'a' }) => ({
        input_data: { parent_task_id: parent || undefined },
        status,
        related_document_ids: id === undefined ? [] : [id],
        result_data: reason === undefined ? null : { error_message: reason },
      }));
    return Response.json({ count: found.length, results: found.slice(0, Number(query.get('page_size'))) });
  });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it('counts only the readings of this request, until the last one', async () => {
  readings = [{ status: 'success' }, { status: 'pending' }, { status: 'pending' }];
  const heard: number[] = [];
  const end = waitForReadings('a', 3, (done) => heard.push(done));
  await vi.advanceTimersByTimeAsync(500);
  expect(heard).toEqual([1]);
  readings = [{ status: 'success' }, { status: 'failure', id: 7, reason: 'Damaged.' }, { status: 'revoked' }];
  await vi.advanceTimersByTimeAsync(1000);
  expect(await end).toEqual({ count: 1, canceled: 1, failed: [{ id: 7, reason: 'Damaged.' }] });
  for (const query of asked) {
    expect(query.get('task_type')).toBe('reprocess_document');
    expect(query.get('parent_task_id')).toBe('a');
    expect(query.has('date_created_after')).toBe(false);
    expect(query.has('date_created_before')).toBe(false);
  }
});

it('ignores a simultaneous failure from another request', async () => {
  readings = [{ status: 'success' }, { parent: 'b', status: 'failure', id: 9, reason: 'Of somebody else.' }];
  expect(await waitForReadings('a', 1, () => {})).toEqual({ count: 0, canceled: 0, failed: [] });
});

it.each(['foreign', 'retry', 'missing', 'overflow'])(
  'rejects a %s failure page between two valid counts',
  async (kind) => {
    vi.stubGlobal('fetch', async (request: Request) => {
      const query = new URL(request.url).searchParams;
      if (query.has('is_complete') || query.get('status') === 'revoked')
        return Response.json({ count: 0, results: [] });
      const isFailure = query.get('status') === 'failure';
      const row = {
        status: 'failure',
        input_data: { parent_task_id: isFailure && kind === 'foreign' ? 'b' : 'a' },
        related_document_ids: [7],
        result_data:
          isFailure && kind === 'retry' ? { next_task_id: 'second' } : { error_message: 'Damaged.' },
      };
      if (isFailure && kind === 'missing') return Response.json({ count: 1 });
      return Response.json({ count: isFailure && kind === 'overflow' ? 2 : 1, results: [row] });
    });
    expect(await waitForReadings('a', 1, () => {})).toBeUndefined();
  },
);

it('cannot report success after a task disappears during a run', async () => {
  readings = [{ status: 'pending' }, { status: 'success' }];
  const end = waitForReadings('a', 2, () => {});
  await vi.advanceTimersByTimeAsync(500);
  readings = [{ status: 'success' }];
  await vi.advanceTimersByTimeAsync(1000);
  expect(await end).toBeUndefined();
});

it('puts the documents with the same reason into one line', () => {
  const text = (id: string, values?: object) => `${id} ${JSON.stringify(values ?? {})}`;
  const failed = [
    { id: 1, reason: 'Damaged.' },
    { id: 2, reason: 'Too long.' },
    { id: 3, reason: 'Damaged.' },
  ];
  const titles = new Map([
    [1, 'One'],
    [2, 'Two'],
    [3, 'Three'],
  ]);
  expect(linesOfFailures({ count: 5, failed }, titles, text as never)).toEqual([
    'One, Three: Damaged.',
    'Two: Too long.',
    'read-more-failed {"count":2}',
  ]);
});

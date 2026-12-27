import { afterEach, beforeEach, expect, it, vi } from 'vitest';

vi.mock('../../address.ts', () => ({
  basePath: 'http://localhost/',
  pageAddress: (path: string) => `http://localhost/${path}`,
  apiAddress: (path: string) => `http://localhost${path}`,
  readCookie: () => undefined,
}));

import { linesOfFailures, waitForReadings } from './readings.ts';

const period = { date_started: '2026-12-01T10:00:00.000001Z', date_done: '2026-12-01T10:00:01.000002Z' };
/** What the server says about the readings in this time. */
let readings: { status: string; id?: number; reason?: string }[];
let asked: URLSearchParams[];

beforeEach(() => {
  vi.useFakeTimers();
  asked = [];
  vi.stubGlobal('fetch', async (request: Request) => {
    const { searchParams: query } = new URL(request.url);
    if (query.has('task_id')) return Response.json({ count: 1, results: [period] });
    asked.push(query);
    const wanted = query.getAll('status');
    const found = readings
      .filter(({ status }) => !query.has('is_complete') || status === 'pending')
      .filter(({ status }) => !wanted.length || wanted.includes(status))
      .map(({ id, reason, status }) => ({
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

it('counts the readings of the time in which the request ran, until the last one', async () => {
  readings = [{ status: 'success' }, { status: 'pending' }, { status: 'pending' }];
  const heard: number[] = [];
  const end = waitForReadings('a', 3, (done) => heard.push(done));
  await vi.advanceTimersByTimeAsync(500);
  expect(heard).toEqual([1]);
  readings = [{ status: 'success' }, { status: 'failure', id: 7, reason: 'Damaged.' }, { status: 'revoked' }];
  await vi.advanceTimersByTimeAsync(1000);
  expect(await end).toEqual({ count: 1, cancelled: 1, failed: [{ id: 7, reason: 'Damaged.' }] });
  for (const query of asked) {
    expect(query.get('task_type')).toBe('reprocess_document');
    expect(query.get('date_created_after')).toBe(period.date_started);
    expect(query.get('date_created_before')).toBe(period.date_done);
  }
});

it('says nothing when somebody else has started readings at the same moment', async () => {
  readings = Array.from({ length: 4 }, () => ({ status: 'failure', id: 9, reason: 'Of somebody else.' }));
  expect(await waitForReadings('a', 3, () => {})).toBeUndefined();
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

import { afterEach, expect, test } from 'vitest';
import { beginWork, currentWork, endWork, runWork, subscribeToWork, type TrashWork } from './work.ts';

const numbers = (count: number) => Array.from({ length: count }, (_, index) => index + 1);

afterEach(endWork);

test('sends many documents in portions and tells how far it is', async () => {
  const seen: (TrashWork | undefined)[] = [];
  const stop = subscribeToWork(() => seen.push(currentWork()));
  const sent: number[][] = [];
  expect(beginWork('empty', 450)).toBe(true);
  await runWork('empty', numbers(450), async (_, ids) => {
    sent.push(ids);
    return ids;
  });
  stop();
  expect(sent.map(({ length }) => length)).toEqual([200, 200, 50]);
  expect(sent.flat()).toEqual(numbers(450));
  expect(seen.map((work) => work?.done)).toEqual([0, 200, 400, 450]);
  expect(currentWork()).toEqual({ action: 'empty', done: 450, total: 450 });
});

test('stops at a failure and still knows what is gone for good', async () => {
  let requests = 0;
  beginWork('empty', 500);
  const work = runWork('empty', numbers(500), async (_, ids) => {
    requests += 1;
    if (requests === 2) throw new Error('refused');
    return ids;
  });
  await expect(work).rejects.toThrow('refused');
  expect(requests).toBe(2);
  expect(currentWork()?.done).toBe(200);
});

test('counts only what the server confirms', async () => {
  beginWork('empty', 3);
  // Somebody has restored one of them in the last moment.
  await runWork('empty', [1, 2, 3], async () => [1, 3]);
  expect(currentWork()).toEqual({ action: 'empty', done: 2, total: 3 });
});

test('is one work at a time, until the end of the first', () => {
  expect(beginWork('restore', 2)).toBe(true);
  expect(beginWork('empty', 5)).toBe(false);
  expect(currentWork()).toEqual({ action: 'restore', done: 0, total: 2 });
  endWork();
  expect(beginWork('empty', 5)).toBe(true);
});

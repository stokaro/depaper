import { expect, it } from 'vitest';
import { allPages, ListChanging } from './all-pages.ts';
import { RequestError } from './failure.ts';

/** A list with short pages. `change` runs before each answer, with its number. */
function listOf(ids: number[], size: number, change: (request: number, ids: number[]) => void = () => {}) {
  let requests = 0;
  const ask = async ({ page }: { page: string }) => {
    requests += 1;
    change(requests, ids);
    const start = (Number(page) - 1) * size;
    if (start > 0 && start >= ids.length) throw new RequestError(404);
    const next = start + size < ids.length ? 'next' : null;
    return { count: ids.length, next, results: ids.slice(start, start + size).map((id) => ({ id })) };
  };
  return { ask, requests: () => requests };
}
const numbers = (count: number) => Array.from({ length: count }, (_, index) => index + 1);
const idsOf = async (list: ReturnType<typeof listOf>) => (await allPages(list.ask)).map(({ id }) => id);

it('reads every page of a long list, and only one of a short one', async () => {
  const long = listOf(numbers(25), 10);
  expect(await idsOf(long)).toEqual(numbers(25));
  expect(long.requests()).toBe(3);
  const short = listOf(numbers(10), 10);
  expect(await idsOf(short)).toEqual(numbers(10));
  expect(short.requests()).toBe(1);
  expect(await idsOf(listOf([], 10))).toEqual([]);
});

it.each([
  ['one more', (ids: number[]) => ids.unshift(99)],
  ['one less', (ids: number[]) => ids.shift()],
  ['one for another', (ids: number[]) => ids.splice(0, 2, 99, 98) && ids.sort((one, other) => other - one)],
])('begins again when the list changes between two pages: %s', async (_, change) => {
  const list = listOf(numbers(25), 10, (request, ids) => request === 2 && change(ids));
  const ids = await idsOf(list);
  expect(new Set(ids).size).toBe(ids.length);
  expect(ids).toHaveLength({ 26: 26, 24: 24, 25: 25 }[ids.length] ?? 0);
  expect(ids.includes(1)).toBe(ids.length === 26);
});

it('begins again when the last page is gone', async () => {
  const list = listOf(numbers(11), 10, (request, ids) => request === 2 && ids.pop());
  expect(await idsOf(list)).toEqual(numbers(10));
});

it('says so when the list never stands still, and passes every other failure on', async () => {
  const restless = listOf(numbers(25), 10, (request, ids) => ids.push(100 + request));
  await expect(allPages(restless.ask)).rejects.toBeInstanceOf(ListChanging);
  const away = () => Promise.reject(new RequestError(undefined));
  await expect(allPages(away)).rejects.toMatchObject({ kind: 'away' });
});

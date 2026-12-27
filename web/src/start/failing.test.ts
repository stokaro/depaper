import { QueryClient, QueryObserver } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RequestError } from '../api/failure.ts';
import { failingPart, report, subscribeToBack } from '../api/server-state.ts';
import { askFailedQueries, unnoticed, watchQueries } from './failing.ts';

vi.mock('../address.ts', () => ({ pageAddress: (path: string) => `/${path}` }));

let queries: QueryClient;
/** The clock belongs to the page, so all tests have the same one, and each goes on where the last one has ended. */
let now = Date.now();
/** What the server answers for each query. */
let answers: Record<string, () => string>;
const fail = (status: number) => () => {
  throw new RequestError(status);
};

beforeEach(() => {
  vi.useFakeTimers({ now });
  vi.stubGlobal('fetch', async () => new Response());
  queries = new QueryClient({ defaultOptions: { queries: { retry: false, networkMode: 'always' } } });
  answers = {};
  watchQueries(queries);
});

afterEach(async () => {
  queries.clear();
  // After this time, nothing runs any more.
  await vi.advanceTimersByTimeAsync(100_000);
  now = Date.now();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const optionsOf = (name: string) => ({ queryKey: [name], queryFn: () => answers[name]?.() ?? 'fine' });

/** An open page with this query. */
function open(name: string) {
  const observer = new QueryObserver<string>(queries, optionsOf(name));
  return { observer, leave: observer.subscribe(() => {}) };
}

const settled = () => vi.waitFor(() => expect(queries.isFetching()).toBe(0));

it('a query that fails counts until it has an answer, also while it is asked again', async () => {
  answers.tags = fail(502);
  open('tags');
  await settled();
  expect(failingPart()).toBe('page');
  answers.tags = () => 'fine';
  const again = queries.refetchQueries({ queryKey: ['tags'] });
  expect(queries.isFetching()).toBe(1);
  expect(failingPart()).toBe('page');
  await again;
  expect(failingPart()).toBeUndefined();
});

it('a query does not count when the page that asked is gone, and not before it fails again', async () => {
  answers.tags = fail(502);
  open('tags').leave();
  await settled();
  const { leave } = open('tags');
  await settled();
  expect(failingPart()).toBe('page');
  leave();
  expect(failingPart()).toBeUndefined();
  answers.tags = () => 'fine';
  open('tags');
  expect(failingPart()).toBeUndefined();
  await settled();
  expect(failingPart()).toBeUndefined();
});

it('the query of the old filter does not count, and the one of the new filter does', async () => {
  answers.slow = fail(504);
  const { observer } = open('slow');
  await settled();
  expect(failingPart()).toBe('page');
  observer.setOptions(optionsOf('piano'));
  await settled();
  expect(failingPart()).toBeUndefined();
  observer.setOptions(optionsOf('slow'));
  await settled();
  expect(failingPart()).toBe('page');
  observer.setOptions({ ...optionsOf('slow'), enabled: false });
  expect(failingPart()).toBeUndefined();
});

it.each([502, 503, 504, 500, 429, undefined])('a question that fails with %s counts', async (status) => {
  answers.list = () => {
    throw new RequestError(status, undefined, new Headers({ 'Retry-After': '30' }));
  };
  open('list');
  await settled();
  expect(failingPart()).toBe('page');
});

it('a question that nobody misses is asked again, and the page says nothing about it', async () => {
  answers.number = fail(503);
  const observer = new QueryObserver<string>(queries, { ...optionsOf('number'), meta: unnoticed });
  observer.subscribe(() => {});
  await settled();
  expect(failingPart()).toBeUndefined();
  answers.number = () => 'fine';
  // Just after its failure, the next round is for it.
  await vi.advanceTimersByTimeAsync(1000);
  await askFailedQueries(queries);
  expect(observer.getCurrentResult().data).toBe('fine');
});

it('a page that still needs the same query keeps it', async () => {
  answers.tags = fail(502);
  const [first] = [open('tags'), open('tags')];
  await settled();
  first.leave();
  expect(failingPart()).toBe('page');
  queries.removeQueries({ queryKey: ['tags'] });
  expect(failingPart()).toBeUndefined();
});

it('an answer with a reason, a request without a page and a change do not count', async () => {
  answers.missing = fail(404);
  answers.busy = fail(503);
  answers.list = fail(502);
  open('missing');
  open('busy').leave();
  await expect(queries.fetchQuery(optionsOf('list'))).rejects.toThrow();
  const change = queries.getMutationCache().build(queries, { mutationFn: async () => fail(502)() });
  await expect(change.execute(undefined)).rejects.toThrow();
  await settled();
  expect(failingPart()).toBeUndefined();
});

it('a query that has failed just now waits for the next round, and one without a failure is not asked', async () => {
  const asked: string[] = [];
  answers.tags = () => {
    asked.push('tags');
    throw new RequestError(502);
  };
  answers.types = () => {
    asked.push('types');
    return 'fine';
  };
  open('tags');
  open('types');
  await settled();
  await askFailedQueries(queries);
  expect(asked).toEqual(['tags', 'types']);
  await vi.advanceTimersByTimeAsync(550);
  await askFailedQueries(queries);
  expect(asked).toEqual(['tags', 'types', 'tags']);
});

const wait = (time: number) => new Promise((done) => setTimeout(done, time));

/** The time between the status of an answer and its body, in milliseconds. */
it.each([1, 5, 100, 700])(
  'a query is asked again whenever it fails, with a body after %d ms',
  async (body) => {
    const stop = subscribeToBack(() => void askFailedQueries(queries));
    const forgotten: number[] = [];
    for (let start = 1; start < 1100; start += 1) {
      // Another address fails first, and its pause can end at any moment of this question.
      report('away');
      await vi.advanceTimersByTimeAsync(start);
      let asked = 0;
      const name = `tags ${start}`;
      const queryFn = async () => {
        asked += 1;
        if (asked > 1) return 'fine';
        report('away');
        await wait(body);
        throw new RequestError(502);
      };
      const leave = new QueryObserver(queries, { queryKey: [name], queryFn }).subscribe(() => {});
      await vi.advanceTimersByTimeAsync(40_000);
      if (asked < 2 || failingPart()) forgotten.push(start);
      leave();
      // After a calm time, the pauses are short again.
      await vi.advanceTimersByTimeAsync(61_000);
    }
    stop();
    expect(forgotten).toEqual([]);
  },
  60_000,
);

it('a slow answer arrives, although the pauses of the others are shorter', async () => {
  const stop = subscribeToBack(() => void askFailedQueries(queries));
  let asked = 0;
  let isBroken = false;
  const queryFn = async () => {
    asked += 1;
    if (isBroken) {
      report('away');
      throw new RequestError(502);
    }
    await wait(12_000);
    return 'fine';
  };
  const leave = new QueryObserver(queries, { queryKey: ['slow'], queryFn }).subscribe(() => {});
  await vi.advanceTimersByTimeAsync(12_100);
  isBroken = true;
  void queries.refetchQueries({ queryKey: ['slow'] });
  await vi.advanceTimersByTimeAsync(100);
  expect(failingPart()).toBe('page');
  isBroken = false;
  // Another address fails again and again.
  const other = setInterval(() => report('away'), 700);
  await vi.advanceTimersByTimeAsync(14_000);
  clearInterval(other);
  expect(failingPart()).toBeUndefined();
  expect(asked).toBe(3);
  leave();
  stop();
});

it('a query is asked again also when somebody has set the clock of the computer back', async () => {
  const stop = subscribeToBack(() => void askFailedQueries(queries));
  answers.tags = () => {
    report('away');
    throw new RequestError(502);
  };
  open('tags');
  await vi.advanceTimersByTimeAsync(100);
  expect(failingPart()).toBe('page');
  answers.tags = () => 'fine';
  vi.setSystemTime(Date.now() - 3_600_000);
  await vi.advanceTimersByTimeAsync(2000);
  expect(failingPart()).toBeUndefined();
  vi.setSystemTime(Date.now() + 3_600_000);
  stop();
});

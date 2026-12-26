import { QueryClient, QueryObserver } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { RequestError } from '../api/failure.ts';
import { failingPart } from '../api/server-state.ts';
import { watchQueries } from './failing.ts';

vi.mock('../address.ts', () => ({ pageAddress: (path: string) => `/${path}` }));

let queries: QueryClient;
/** What the server answers for each query. */
let answers: Record<string, () => string>;
const fail = (status: number) => () => {
  throw new RequestError(status);
};

beforeEach(() => {
  queries = new QueryClient({ defaultOptions: { queries: { retry: false, networkMode: 'always' } } });
  answers = {};
  watchQueries(queries);
});

afterEach(() => queries.clear());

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
  answers.list = fail(502);
  open('missing');
  await expect(queries.fetchQuery(optionsOf('list'))).rejects.toThrow();
  const change = queries.getMutationCache().build(queries, { mutationFn: async () => fail(502)() });
  await expect(change.execute(undefined)).rejects.toThrow();
  await settled();
  expect(failingPart()).toBeUndefined();
});

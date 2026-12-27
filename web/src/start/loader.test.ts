import { QueryClient, QueryObserver } from '@tanstack/react-query';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { loader, seldom } from './loader.ts';

/** Seconds since the start, at which a request began, ended or was canceled. */
let log: string[];
/** Seconds that the server needs for one answer. */
let time: number;
let queries: QueryClient;
let close: () => void;

const seconds = () => Math.round(Date.now() / 100) / 10;
const wait = (duration: number) => vi.advanceTimersByTimeAsync(duration * 1000);

/** A page that shows the list. */
function show(): void {
  const observer = new QueryObserver(queries, {
    queryKey: ['documents', 'page'],
    queryFn: ({ signal }) =>
      new Promise((accept) => {
        log.push(`begin ${seconds()}`);
        const timer = setTimeout(() => {
          log.push(`end ${seconds()}`);
          accept(seconds());
        }, time * 1000);
        signal.addEventListener('abort', () => {
          clearTimeout(timer);
          log.push(`canceled ${seconds()}`);
        });
      }),
  });
  close = observer.subscribe(() => {});
}

beforeEach(() => {
  vi.useFakeTimers({ now: 0 });
  log = [];
  time = 0.1;
  queries = new QueryClient();
});
afterEach(() => {
  close();
  queries.clear();
  vi.useRealTimers();
});

test('messages that come together load the list once, and the next ones wait for the pause', async () => {
  show();
  await wait(1);
  log = [];
  const { soon } = loader(queries, 'documents');
  soon();
  soon();
  await wait(1);
  soon();
  await wait(10);
  expect(log).toEqual(['begin 1.2', 'end 1.3', 'begin 6.3', 'end 6.4']);
});

test('a list that needs longer than the pause comes to its end while messages arrive', async () => {
  show();
  await wait(1);
  log = [];
  time = 7;
  const { soon } = loader(queries, 'documents');
  for (let message = 0; message < 200; message += 1) {
    soon();
    await wait(0.1);
  }
  await wait(30);
  expect(log).toEqual(['begin 1.2', 'end 8.2', 'begin 13.2', 'end 20.2', 'begin 25.2', 'end 32.2']);
});

test('a message during the first load of a page is not lost', async () => {
  time = 2;
  show();
  await wait(1);
  loader(queries, 'documents').soon();
  await wait(20);
  expect(log).toEqual(['begin 0', 'end 2', 'begin 7', 'end 9']);
});

test('the end of an own change does not wait for an older request', async () => {
  show();
  await wait(1);
  log = [];
  time = 3;
  const { soon, now } = loader(queries, 'documents');
  soon();
  await wait(1);
  now();
  await wait(20);
  expect(log).toEqual(['begin 1.2', 'canceled 2', 'begin 2', 'end 5']);
});

test('without a list on the page nothing is asked, and a message still counts later', async () => {
  close = () => {};
  const { soon } = loader(queries, 'documents');
  soon();
  await wait(1);
  show();
  await wait(1);
  soon();
  await wait(10);
  expect(log).toEqual(['begin 1', 'end 1.1', 'begin 5.2', 'end 5.3']);
});

test('something less important waits longer, also after a load that did not come from a message', async () => {
  let quietUntil = 0;
  time = 2;
  show();
  const stop = queries.getQueryCache().subscribe(({ query }) => {
    if (query.state.fetchStatus === 'idle') quietUntil = query.state.dataUpdatedAt + seldom(time * 1000);
  });
  await wait(2.5);
  const { soon } = loader(queries, 'documents', () => quietUntil - Date.now());
  const messages = async (seconds: number) => {
    for (let message = 0; message < seconds * 10; message += 1) {
      soon();
      await wait(0.1);
    }
  };
  await messages(30);
  expect(log).toEqual(['begin 0', 'end 2', 'begin 22', 'end 24']);
  await messages(25);
  expect(log.slice(4)).toEqual(['begin 44', 'end 46']);
  stop();
  expect([seldom(100), seldom(2000)]).toEqual([5000, 20_000]);
});

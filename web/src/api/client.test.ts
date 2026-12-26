import { afterEach, beforeEach, expect, it, vi } from 'vitest';

vi.mock('../address.ts', () => ({
  basePath: 'http://localhost/',
  pageAddress: (path: string) => `http://localhost/${path}`,
  readCookie: () => undefined,
}));

import { api, longestSilence } from './client.ts';
import { isAway } from './failure.ts';
import { isCalm } from './server-state.ts';

/** Answers nothing until somebody gives up, as a server behind a broken network. */
const silent = (request: Request, init?: RequestInit) =>
  new Promise<Response>((_, fail) => {
    const { signal = request.signal } = init ?? {};
    signal?.addEventListener('abort', () => fail(new DOMException('Stopped', 'AbortError')));
  });

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('fetch', async (request: Request | string, init?: RequestInit) =>
    typeof request === 'string' ? new Response() : silent(request, init),
  );
});

afterEach(async () => {
  // The clock for failures belongs to the page, so it has to come to rest.
  await vi.advanceTimersByTimeAsync(100_000);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** What has become of a request. */
function followed(request: Promise<unknown>) {
  const state: { end?: unknown } = {};
  request.then(
    (answer) => {
      state.end = answer;
    },
    (error) => {
      state.end = error;
    },
  );
  return state;
}

it('a question without an answer is a failure after a time, and the clock hears of it', async () => {
  const question = followed(api.GET('/api/tags/'));
  await vi.advanceTimersByTimeAsync(longestSilence - 1000);
  expect(question.end).toBeUndefined();
  expect(isCalm()).toBe(true);
  await vi.advanceTimersByTimeAsync(1000);
  expect(isAway(question.end)).toBe(true);
  expect(isCalm()).toBe(false);
});

it('a question that takes its data with POST is a question too', async () => {
  const question = followed(api.POST('/api/documents/selection_data/', { body: { documents: [1] } }));
  await vi.advanceTimersByTimeAsync(longestSilence);
  expect(isAway(question.end)).toBe(true);
});

it('a change waits for its answer, because nobody could say whether it still arrives', async () => {
  const change = followed(api.PATCH('/api/tags/{id}/', { params: { path: { id: 1 } }, body: { name: 'a' } }));
  await vi.advanceTimersByTimeAsync(10 * longestSilence);
  expect(change.end).toBeUndefined();
});

it('a page that stops its question is no failure', async () => {
  const stop = new AbortController();
  const question = followed(api.GET('/api/tags/', { signal: stop.signal }));
  await vi.advanceTimersByTimeAsync(1000);
  stop.abort();
  await vi.advanceTimersByTimeAsync(0);
  expect(question.end).toBeInstanceOf(DOMException);
  expect(isCalm()).toBe(true);
});

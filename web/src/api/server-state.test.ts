import { beforeEach, expect, test, vi } from 'vitest';
import { report, type ServerState, serverState, subscribeToServer } from './server-state.ts';

vi.mock('../address.ts', () => ({ pageAddress: (path: string) => `/${path}` }));

let answers: ((isBack: boolean) => void)[];
const states: ServerState[] = [];
subscribeToServer((state) => states.push(state));

beforeEach(() => {
  vi.useFakeTimers();
  answers = [];
  vi.stubGlobal('fetch', () => new Promise((resolve) => answers.push((isBack) => resolve({ ok: isBack }))));
});

test('an answer that is older than the failure does not bring the server back', async () => {
  report('away');
  // The server has sent this answer before the connection broke.
  report();
  expect(serverState()).toBe('away');
  await vi.advanceTimersByTimeAsync(0);
  expect(answers).toHaveLength(1);
  // Another late answer. The first question is out of date now.
  report();
  await vi.advanceTimersByTimeAsync(0);
  answers[0]?.(true);
  await vi.advanceTimersByTimeAsync(0);
  expect(serverState()).toBe('away');
  answers[1]?.(false);
  await vi.advanceTimersByTimeAsync(1999);
  expect(answers).toHaveLength(2);
  await vi.advanceTimersByTimeAsync(1);
  answers[2]?.(true);
  await vi.advanceTimersByTimeAsync(0);
  expect(states).toEqual(['away', 'ready']);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

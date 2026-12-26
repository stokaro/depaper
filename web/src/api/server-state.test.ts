import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../address.ts', () => ({ pageAddress: (path: string) => `/${path}` }));

/** Each test has a module of its own, because the state belongs to the page. */
async function begin() {
  vi.resetModules();
  const server = await import('./server-state.ts');
  const events: string[] = [];
  server.subscribeToServer((state) => events.push(state));
  server.subscribeToBack((isAll) => events.push(isAll ? 'all again' : 'failed again'));
  return { ...server, events };
}

/** What `healthz` answers. A promise is an answer that is still on its way. */
let health: boolean | Promise<boolean>;
let questions: number;

beforeEach(() => {
  vi.useFakeTimers();
  health = true;
  questions = 0;
  vi.stubGlobal('fetch', async () => {
    questions += 1;
    return { ok: await health };
  });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const seconds = (count: number) => vi.advanceTimersByTimeAsync(1000 * count);

describe('a server that is away', () => {
  it('comes back once, and everything loads again', async () => {
    const { report, serverState, events } = await begin();
    health = false;
    report('away');
    report('away');
    await seconds(0);
    expect(serverState()).toBe('away');
    await seconds(20);
    // After 1, 3, 7, 12 and 17 seconds, and the first one that has found out.
    expect(questions).toBe(6);
    health = true;
    await seconds(5);
    expect(events).toEqual(['away', 'ready', 'all again']);
    await seconds(120);
    expect(questions).toBe(7);
  });

  it('does not come back with an answer that is older than the failure', async () => {
    const { report, serverState } = await begin();
    health = false;
    report('away');
    await seconds(0);
    report();
    await seconds(0);
    expect(serverState()).toBe('away');
    expect(questions).toBe(1);
  });

  it('is asked at once if the user wants it, and only the newest answer counts', async () => {
    const { report, serverState, askNow } = await begin();
    health = false;
    report('away');
    await seconds(0);
    let answer = (_: boolean) => {};
    health = new Promise((resolve) => {
      answer = resolve;
    });
    askNow();
    await seconds(0);
    health = false;
    askNow();
    await seconds(0);
    answer(true);
    await seconds(0);
    expect(serverState()).toBe('away');
  });

  it('is asked with longer pauses if it comes and goes', async () => {
    const { report, subscribeToBack, events } = await begin();
    // Everything that loads again fails again.
    subscribeToBack(() => {
      health = false;
      report('away');
      setTimeout(() => {
        health = true;
      }, 10);
    });
    health = false;
    report('away');
    await seconds(0);
    health = true;
    await seconds(60);
    expect(events.filter((event) => event === 'all again')).toHaveLength(6);
  });
});

describe('one address that fails while the others work', () => {
  const address = 'http://server/api/tasks/';

  it('is not forgotten if it fails right before the end of a pause', async () => {
    const { report, isCalm, events } = await begin();
    report('away', false, address);
    // A query repeats itself after the same time. It has failed, and does not know it yet.
    await vi.advanceTimersByTimeAsync(996);
    report('away', false, address);
    await vi.advanceTimersByTimeAsync(1000);
    expect(events).toEqual([]);
    expect(isCalm()).toBe(false);
    await vi.advanceTimersByTimeAsync(1100);
    expect(events).toEqual(['failed again']);
    // In the middle of a pause, a failure changes nothing.
    report('away', false, address);
    await seconds(2);
    report('away', false, address);
    await seconds(2);
    expect(events).toEqual(['failed again', 'failed again']);
  });

  it('is asked again after a growing pause, whatever the others answer', async () => {
    const { report, serverState, subscribeToBack, events } = await begin();
    const times: number[] = [];
    const ask = () => {
      times.push(Math.round(Date.now() / 1000));
      report('away', false, address);
    };
    const start = Math.round(Date.now() / 1000);
    subscribeToBack(ask);
    ask();
    for (let second = 0; second < 90; second += 1) {
      report(undefined, false, 'http://server/api/documents/');
      await seconds(1);
    }
    expect(times.map((time) => time - start)).toEqual([0, 1, 3, 7, 15, 30, 55, 80]);
    expect(serverState()).toBe('ready');
    expect(events).not.toContain('all again');
  });

  it('is named from the third failure to the next answer', async () => {
    const { report, failingParts } = await begin();
    for (const names of [[], [], [address]]) {
      report('away', false, address);
      expect(failingParts()).toEqual(names);
      await seconds(8);
    }
    report(undefined, false, address);
    expect(failingParts()).toEqual([]);
  });

  it('is forgotten when nobody asks for it any more', async () => {
    const { report, failingParts, subscribeToBack } = await begin();
    const stop = subscribeToBack(() => report('away', false, address));
    report('away', false, address);
    await seconds(10);
    expect(failingParts()).toEqual([address]);
    stop();
    report('away', false, 'http://server/api/tags/');
    await seconds(60);
    report('away', false, 'http://server/api/tags/');
    await seconds(60);
    expect(failingParts()).toEqual([]);
  });

  it('begins with the first pause again after a calm time', async () => {
    const { report, events } = await begin();
    for (let index = 0; index < 4; index += 1) {
      report('away', false, address);
      await seconds(20);
    }
    await seconds(61);
    events.length = 0;
    report('away', false, address);
    await seconds(1);
    expect(events).toEqual(['failed again']);
  });

  it('keeps a request waiting that must know what the server has', async () => {
    const { report, isCalm } = await begin();
    expect(isCalm()).toBe(true);
    report('away', true, address);
    expect(isCalm()).toBe(false);
    await seconds(0.5);
    expect(isCalm()).toBe(false);
    await seconds(1);
    expect(isCalm()).toBe(true);
  });
});

it('without a session, nothing is asked', async () => {
  const { report, signedIn, events } = await begin();
  report('away');
  report('signed-out');
  report('away');
  await seconds(60);
  expect(events).toEqual(['signed-out']);
  signedIn();
  expect(events).toEqual(['signed-out', 'ready', 'all again']);
});

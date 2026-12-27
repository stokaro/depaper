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
/** The status of a server that is not there. */
let gone: number;
let questions: number;

beforeEach(() => {
  vi.useFakeTimers();
  health = true;
  gone = 502;
  questions = 0;
  vi.stubGlobal('fetch', async () => {
    questions += 1;
    return new Response(null, { status: (await health) ? 200 : gone });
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

it.each([
  [502, 'away'],
  [503, 'away'],
  [504, 'away'],
  // A proxy can refuse this address, and the rest of the server works.
  [403, 'ready'],
  [404, 'ready'],
  [500, 'ready'],
])('an answer with the status %d means that the server is %s', async (status, state) => {
  const { report, serverState, events } = await begin();
  health = false;
  gone = status;
  report('broken');
  await seconds(1.1);
  expect(serverState()).toBe(state);
  expect(events).toEqual([state === 'ready' ? 'failed again' : 'away']);
});

describe('one address that fails while the others work', () => {
  it('is not forgotten if it fails right before the end of a pause', async () => {
    const { report, isCalm, events } = await begin();
    report('away');
    // A query repeats itself after the same time. It has failed, and does not know it yet.
    await vi.advanceTimersByTimeAsync(996);
    report('away');
    await vi.advanceTimersByTimeAsync(10);
    // The end does not move, because others wait for it. Another round follows.
    expect(events).toEqual(['failed again']);
    expect(isCalm()).toBe(false);
    await vi.advanceTimersByTimeAsync(2000);
    expect(events).toEqual(['failed again', 'failed again']);
    expect(isCalm()).toBe(true);
  });

  it('is asked again after a growing pause, whatever the others answer', async () => {
    const { report, serverState, subscribeToBack, events } = await begin();
    const times: number[] = [];
    const ask = () => {
      times.push(Math.round(Date.now() / 1000));
      report('away');
    };
    const start = Math.round(Date.now() / 1000);
    subscribeToBack(ask);
    ask();
    for (let second = 0; second < 90; second += 1) {
      report();
      await seconds(1);
    }
    expect(times.map((time) => time - start)).toEqual([0, 1, 3, 7, 15, 30, 55, 80]);
    expect(serverState()).toBe('ready');
    expect(events).not.toContain('all again');
  });

  it('is named as long as somebody needs it, and the page says more than the imports', async () => {
    const { setFailing, failingPart, subscribeToFailingPart } = await begin();
    const seen: unknown[] = [];
    subscribeToFailingPart(() => seen.push(failingPart()));
    setFailing('uploads', 'quiet');
    expect(failingPart()).toBeUndefined();
    setFailing('uploads', 'imports');
    setFailing('tags', 'page');
    setFailing('types', 'page');
    setFailing('tags');
    setFailing('types');
    setFailing('uploads');
    expect(seen).toEqual(['imports', 'page', 'imports', undefined]);
  });

  it('is not named after a stop of the whole server, before it fails again', async () => {
    const { report, setFailing, failingPart, serverState } = await begin();
    health = false;
    setFailing('tags', 'page');
    report('away');
    await seconds(0);
    expect(serverState()).toBe('away');
    setFailing('types', 'page');
    health = true;
    await seconds(5);
    expect(serverState()).toBe('ready');
    expect(failingPart()).toBeUndefined();
    setFailing('types', 'page');
    expect(failingPart()).toBe('page');
  });

  it('begins with the first pause again after a calm time', async () => {
    const { report, events } = await begin();
    for (let index = 0; index < 4; index += 1) {
      report('away');
      await seconds(20);
    }
    await seconds(61);
    events.length = 0;
    report('away');
    await seconds(1);
    expect(events).toEqual(['failed again']);
  });

  it('is a new failure when everything has worked again in between', async () => {
    const { report, setFailing, subscribeToBack, events } = await begin();
    subscribeToBack(() => setFailing('tags'));
    for (let index = 0; index < 6; index += 1) {
      report('away');
      setFailing('tags', 'page');
      events.length = 0;
      await seconds(1.1);
      expect(events).toEqual(['failed again']);
      await seconds(11);
    }
  });

  it('is the same failure when it comes late, or while another part still fails', async () => {
    const { report, setFailing, subscribeToBack } = await begin();
    const times: number[] = [];
    // The answer to each question needs 12 seconds.
    subscribeToBack(() => {
      times.push(Math.round(Date.now() / 1000));
      setTimeout(() => {
        report('away');
        setFailing('tags', 'page');
      }, 12_000);
    });
    report('away');
    setFailing('tags', 'page');
    await seconds(90);
    const gaps = times.slice(1).map((time, index) => time - (times[index] ?? 0));
    expect(gaps.length).toBeGreaterThan(3);
    expect(gaps).toEqual(gaps.toSorted((one, other) => one - other));
    expect(gaps.at(-1)).toBeGreaterThan(25);
  });

  it('begins with the first pause again when a file arrives after a lost one', async () => {
    const { report, fileLost, fileArrived, events } = await begin();
    for (let index = 0; index < 7; index += 1) {
      report('away');
      fileLost();
      events.length = 0;
      await seconds(1.1);
      expect(events).toEqual(['failed again']);
      fileArrived();
    }
  });

  it.each([2, 12, 30])('has growing pauses for files that are lost after %d seconds each', async (time) => {
    const { report, fileLost, subscribeToBack } = await begin();
    const send = () =>
      setTimeout(() => {
        report('away');
        fileLost();
        lostAt = Date.now();
      }, 1000 * time);
    let lostAt = 0;
    const pauses: number[] = [];
    subscribeToBack(() => {
      pauses.push(Math.round((Date.now() - lostAt) / 1000));
      send();
    });
    send();
    await seconds(7 * (time + 25));
    expect(pauses.slice(0, 7)).toEqual([1, 2, 4, 8, 15, 25, 25]);
  });

  it('keeps its growing pauses when files arrive and none was lost', async () => {
    const { report, fileArrived, subscribeToBack } = await begin();
    const times: number[] = [];
    const ask = () => {
      times.push(Math.round(Date.now() / 1000));
      report('away');
    };
    subscribeToBack(ask);
    ask();
    for (let second = 0; second < 60; second += 1) {
      fileArrived();
      await seconds(1);
    }
    expect(times.map((one) => one - (times[0] ?? 0))).toEqual([0, 1, 3, 7, 15, 30, 55]);
  });

  it('is a reason to load everything once when it was a change, because nobody knows the result', async () => {
    const { report, events } = await begin();
    report('away', true);
    await seconds(1.1);
    expect(events).toEqual(['all again']);
    report('away');
    await seconds(2.1);
    expect(events).toEqual(['all again', 'failed again']);
  });

  it('is not asked again before the time that a failure has named', async () => {
    const { report, askNow, events } = await begin();
    report('busy', false, 10);
    await seconds(9);
    expect(events).toEqual([]);
    await seconds(1.1);
    expect(events).toEqual(['failed again']);
    // The user does not have to wait, and the old time is over then.
    report('away', false, 50);
    await seconds(1);
    report('away', false, 40);
    askNow();
    expect(events).toHaveLength(2);
    await seconds(5);
    expect(events).toHaveLength(3);
  });

  it('is asked in the next round if it says later that it has failed, or was left out', async () => {
    const { report, setFailing, askNow, isCalm, events } = await begin();
    // The status of the answer comes at once, and its body after the end of the pause.
    report('away');
    await seconds(1.6);
    expect(events).toEqual(['failed again']);
    expect(isCalm()).toBe(true);
    setFailing('tags', 'page');
    expect(isCalm()).toBe(false);
    await seconds(2.1);
    expect(events).toHaveLength(2);
    // Nobody asked for it in this round. The user does not have to wait, and the clock goes on by itself.
    expect(isCalm()).toBe(true);
    askNow();
    expect(events).toHaveLength(3);
    await seconds(5 + 4 + 0.1);
    expect(events).toHaveLength(4);
    setFailing('tags');
    await seconds(60);
    expect(events).toHaveLength(4);
  });

  it('is not asked before the time that each new answer names', async () => {
    const { report, setFailing, subscribeToBack } = await begin();
    const start = Date.now();
    const times: number[] = [];
    const ask = () => {
      times.push(Math.round((Date.now() - start) / 1000));
      setTimeout(() => {
        report('busy', false, 30);
        setFailing('tags', 'page');
      }, 50);
    };
    subscribeToBack(ask);
    ask();
    await seconds(125);
    expect(times).toEqual([0, 30, 60, 90, 120]);
  });

  it('waits for the time that it names although another one of the round has its answer before', async () => {
    const { report, setFailing, isCalm, events } = await begin();
    report('away');
    setFailing('tags', 'page');
    setFailing('types', 'page');
    await seconds(1.1);
    expect(events).toHaveLength(1);
    setFailing('tags');
    expect(isCalm()).toBe(true);
    report('busy', false, 30);
    await seconds(29);
    expect(events).toHaveLength(1);
    await seconds(1.1);
    expect(events).toHaveLength(2);
  });

  it('does not wait for a named time without an end', async () => {
    const { report, events } = await begin();
    report('away', false, 86_400);
    await seconds(59);
    expect(events).toEqual([]);
    await seconds(2);
    expect(events).toEqual(['failed again']);
  });

  it('comes back although another one fails again and again by its own timer, and names a time', async () => {
    const { report, subscribeToBack } = await begin();
    const poll = setInterval(() => report('away', false, 30), 20_000);
    report('away', false, 30);
    const start = Date.now();
    const times: number[] = [];
    subscribeToBack(() => {
      times.push(Math.round((Date.now() - start) / 1000));
      report('away', false, 30);
    });
    await seconds(125);
    clearInterval(poll);
    expect(times).toEqual([30, 60, 90, 120]);
  });

  it('counts for a question whatever the status is, and not for a reason that stays', async () => {
    const { report, isCalm } = await begin();
    for (const kind of ['refused', 'forbidden', 'missing', undefined] as const) report(kind);
    // The server has not made these changes. Only the user can send them again.
    report('busy', true, 5);
    report('broken', true);
    expect(isCalm()).toBe(true);
    for (const kind of ['away', 'busy', 'broken', 'full'] as const) {
      report(kind);
      expect(isCalm()).toBe(false);
      await seconds(20);
      expect(isCalm()).toBe(true);
    }
  });

  it('does not make a server that is away wait for the named time', async () => {
    const { report, serverState } = await begin();
    health = false;
    report('away', false, 100);
    await seconds(0);
    expect(serverState()).toBe('away');
    health = true;
    await seconds(2);
    expect(serverState()).toBe('ready');
  });

  it('keeps a request waiting that must know what the server has', async () => {
    const { report, isCalm } = await begin();
    expect(isCalm()).toBe(true);
    report('away', true);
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

/** Numbers that look random and are the same in each run. */
function numbers(seed: number): () => number {
  let last = seed;
  return () => {
    last = (last * 1_103_515_245 + 12_345) % 2 ** 31;
    return last / 2 ** 31;
  };
}

/** A part of the page. It asks at the beginning, when the clock says so, and some also by a timer of their own. */
function part(server: Awaited<ReturnType<typeof begin>>, random: () => number, isBroken: () => boolean) {
  const slowest = random() < 0.3 ? 8000 : 400;
  const isQuery = random() < 0.6;
  const own = random() < 0.4 ? 5000 + random() * 30_000 : 0;
  const named = random() < 0.4 ? Math.ceil(random() * 90) : 0;
  const kind = random() < 0.5 ? 'away' : 'busy';
  // Some answers have a body that comes long after the status.
  const body = random() < 0.2 ? 1500 : 20;
  const wait = (time: number) => new Promise((done) => setTimeout(done, time));
  let failedAt = 0;
  const one = { isFine: false, isAsking: false, hasFailed: false, asked: 0, own };
  const ask = async () => {
    if (one.isAsking) return;
    Object.assign(one, { isAsking: true, hasFailed: false });
    for (let tries = 0; ; tries += 1) {
      one.asked += 1;
      await wait(5 + random() * slowest);
      if (!isBroken()) break;
      server.report(kind, false, named);
      // Whoever asks hears of the failure a moment later.
      await wait(random() * body);
      if (!isQuery || named > 10 || !server.isShortFailure() || tries === 2) {
        Object.assign(one, { isAsking: false, hasFailed: true, isFine: false });
        failedAt = Date.now();
        return server.setFailing(one, isQuery ? 'page' : 'quiet');
      }
      await wait(1000 * (named || 2 ** tries));
    }
    server.report();
    server.setFailing(one);
    Object.assign(one, { isAsking: false, isFine: true });
  };
  server.subscribeToBack((isAll) => {
    if (isAll || (one.hasFailed && !server.isJustNow(failedAt))) void ask();
  });
  if (own) setInterval(() => void ask(), own);
  void ask();
  return one;
}

it('everything comes back, whatever fails together, and nothing is asked too often', async () => {
  for (let seed = 1; seed <= 200; seed += 1) {
    const random = numbers(seed);
    const server = await begin();
    let isAway = false;
    let isBroken = true;
    vi.stubGlobal('fetch', async () => {
      await new Promise((done) => setTimeout(done, random() * 900));
      return new Response(null, { status: isAway ? 503 : 200 });
    });
    const parts = Array.from({ length: 1 + Math.floor(random() * 5) }, () =>
      part(server, random, () => isBroken || isAway),
    );
    await seconds(60 + random() * 60);
    const before = parts.map(({ asked }) => asked);
    await seconds(60);
    for (const [index, { asked, own }] of parts.entries()) {
      // A timer of its own can begin three attempts each time.
      const most = 6 + 3 * (own && Math.ceil(60_000 / own));
      expect(asked - (before[index] ?? 0), `seed ${seed}`).toBeLessThanOrEqual(most);
    }
    if (random() < 0.3) {
      isAway = true;
      await seconds(20 + random() * 20);
      isAway = false;
    }
    isBroken = false;
    await seconds(75);
    expect(
      parts.every(({ isFine }) => isFine),
      `seed ${seed}`,
    ).toBe(true);
    vi.clearAllTimers();
  }
}, 60_000);

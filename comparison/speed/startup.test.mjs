import assert from 'node:assert/strict';
import test from 'node:test';
import { elapsed, memory, finish, startupRequest } from './startup.mjs';

test('the client and server share a clock on the Docker host', () => {
  const started = '2026-12-30T00:00:00.732323478Z';
  const end = Date.parse('2026-12-30T00:00:01.100Z');
  assert.equal(elapsed(started, end), 368);
  for (const [first, last] of [['', end], [started, NaN], [started, end - 500], [started, end + 0.1]]) {
    assert.throws(() => elapsed(first, last));
  }
});

test('accept only the expected archive', () => {
  const empty = { count: 0, results: [] };
  assert.equal(finish(empty, 0, () => 101), 101);
  assert.throws(() => finish(empty, 1000));
  assert.throws(() => finish({ ...empty, results: [{}] }, 0));
  const results = Array.from({ length: 25 }, (_, i) => {
    const number = String(i + 1).padStart(7, '0');
    return { id: i + 1, title: 'Letter ' + number, content: 'A\nReference ' + number };
  });
  const page = { count: 1000, results };
  assert.equal(finish(page, 1000, () => 202), 202);
  results[0].id = 10;
  assert.throws(() => finish(page, 1000));
});

test('use the median of three memory readings in MiB', () => {
  assert.equal(memory(['1.25GiB / 4GiB', '512KiB / 4GiB', '218.4MiB / 4GiB']), 218.4);
  for (const invalid of ['0B', '-- / --', '9GB / 4GiB', '-1MiB', '1.0MiB garbage']) {
    assert.throws(() => memory(['10MiB / 4GiB', invalid, '11MiB / 4GiB']));
  }
  assert.throws(() => memory([]));
});

test('reject inconsistent limits and impossible memory usage', () => {
  for (const bad of ['10MiB / 8GiB', '7GiB / 4GiB', '10MiB / 0MiB']) {
    assert.throws(() => memory(['10MiB / 4GiB', '20MiB / 4096MiB', bad]));
  }
});

test('the first API request can take longer to start than the root page', async (t) => {
  const calls = [];
  const statuses = [503, 502, 200];
  t.mock.method(globalThis, 'fetch', async () => {
    const status = statuses.shift();
    calls.push(status);
    return new Response(null, { status });
  });
  const result = await startupRequest('http://127.0.0.1:8000/', {}, performance.now() + 5000);
  assert.equal(result.status, 200);
  assert.deepEqual(calls, [503, 502, 200]);
  statuses.push(401, 403, 400, 500);
  for (const status of [...statuses]) {
    const response = await startupRequest('http://127.0.0.1:8000/', {}, performance.now() + 5000);
    assert.equal(response.status, status);
  }
  await assert.rejects(startupRequest('http://127.0.0.1:8000/', {}, performance.now() - 1), /timed out/);
  assert.equal(calls.length, 7);
});

import assert from 'node:assert/strict';
import test from 'node:test';
import { rebuilt } from './startup.mjs';

const started = '2026-12-30T00:00:00.010Z';
const finished = '2026-12-30T00:00:18.015Z';

function letter(id) {
  const number = String(id).padStart(7, '0');
  return { id, title: 'Letter ' + number, content: 'A\nReference ' + number };
}

function answer(id) {
  return { count: 1, results: [letter(id)] };
}

function first(count) {
  return { count, results: Array.from({ length: 25 }, (_, i) => letter(i + 1)) };
}

test('rebuilding requires the whole archive and three exact search results', async () => {
  for (const count of [1000, 20000, 100000]) {
    const ids = [1, count / 2, count];
    const expected = ['documents/?ordering=id&page_size=25', ...ids.map((id) =>
      'documents/?query=%22Reference%20' + String(id).padStart(7, '0') + '%22&page_size=25')];
    const replies = [first(count), ...ids.map(answer)];
    const request = async (path, method, data, token) => {
      assert.equal(path, expected.shift());
      assert.equal(method, 'GET');
      assert.equal(data, undefined);
      assert.equal(token, 'trial');
      return replies.shift();
    };
    assert.equal(await rebuilt(request, 'trial', count, started, finished), 18005);
    assert.deepEqual(expected, []);
  }
});

test('reject a bad rebuild even if the command returned success', async () => {
  for (const [position, bad] of [
    [0, first(999)],
    [1, { count: 0, results: [] }],
    [2, answer(501)],
    [2, { count: 2, results: [letter(500), letter(501)] }],
    [3, { count: 1, results: [{ ...letter(1000), content: 'another letter' }] }],
  ]) {
    const replies = [first(1000), answer(1), answer(500), answer(1000)];
    replies[position] = bad;
    await assert.rejects(rebuilt(async () => replies.shift(), 'trial', 1000, started, finished),
      /Expected the sample letter|Unexpected number/);
  }
  for (const end of [started, '0001-01-01T00:00:00Z', '']) {
    const replies = [first(1000), answer(1), answer(500), answer(1000)];
    await assert.rejects(rebuilt(async () => replies.shift(), 'trial', 1000, started, end),
      /Invalid/);
  }
});

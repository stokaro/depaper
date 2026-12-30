import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { once } from 'node:events';
import test from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { checkPage, measure, slow } from './lists.mjs';

const rows = Array.from({ length: 10 }, (_, n) => {
  const id = 100 * (n + 1);
  const number = String(id).padStart(7, '0');
  return { id, title: 'Offer ' + number, content: 'Sample\nReference ' + number + '\n' };
});

test('reject a fast response when the count, identities or text are wrong', () => {
  const check = (results, count = 10) => checkPage({ count, results }, 1000, 'sample-reader');
  check(rows);
  assert.throws(() => check(rows, 1000));
  assert.throws(() => check(rows.slice(1)));
  assert.throws(() => check([rows[9], ...rows.slice(1)]));
  assert.throws(() => check([{ ...rows[0], content: 'Sample' }, ...rows.slice(1)]));
  assert.throws(() => checkPage({ count: 1000, results: rows }, 1000, 'sample-owner'));
});

test('a 200 ms delay in the list endpoint trips the regular check', async (t) => {
  const server = createServer(async (req, res) => {
    assert.equal(req.url, '/api/documents/?ordering=id&page_size=25');
    await sleep(200);
    res.end(JSON.stringify({ count: 10, results: rows }));
  });
  server.listen(0, '127.0.0.1');
  t.after(() => server.close());
  await once(server, 'listening');
  const url = 'http://127.0.0.1:' + server.address().port;
  const result = await measure(url, 'trial', 1000, 'sample-reader', 3);
  assert.ok(slow(result, 1000, 'sample-reader'));
  assert.ok(!slow({ median: 24 }, 1000, 'sample-reader'));
});

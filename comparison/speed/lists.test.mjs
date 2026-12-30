import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { once } from 'node:events';
import test from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { checkPage, measure, queries, slow, thumbnails } from './lists.mjs';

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

function letter(id) {
  const number = String(id).padStart(7, '0');
  return { id, title: 'Bill ' + number, content: 'Example\nReference ' + number + '\n' };
}

test('check the intersection of five filters before accepting a time', () => {
  const [filtered] = queries(1000);
  const page = {
    count: 44,
    results: [
      161, 162, 163, 261, 262, 263, 461, 462, 463, 561, 562, 563, 601,
      602, 603, 611, 612, 613, 621, 622, 623, 631, 632, 633, 641,
    ].map(letter),
  };
  filtered.check(page);
  assert.throws(() => filtered.check({ ...page, count: 45 }));
  assert.throws(() => filtered.check({ ...page, results: page.results.slice(1) }));
  for (const id of [61, 164, 361, 151]) {
    assert.throws(() => filtered.check({ ...page, results: [letter(id), ...page.results.slice(1)] }));
  }
});

test('a fast empty search index is not a measurement', () => {
  for (const count of [1000, 20000, 100000]) {
    const [, search, complete] = queries(count);
    search.check({ count: 1, results: [letter(427)] });
    assert.throws(() => search.check({ count: 0, results: [] }));
    assert.throws(() => search.check({ count: 1, results: [letter(428)] }));
    assert.throws(() => search.check({ count: 1, results: [{ ...letter(427), content: '' }] }));
    complete.check(['Reference']);
    assert.throws(() => complete.check([]));
    assert.throws(() => complete.check(['other']));
    assert.throws(() => complete.check(['Reference', null]), /autocomplete/);
    assert.throws(() => complete.check([42, 'reference']), /autocomplete/);
  }
});

test('check the 25 thumbnail files even if every response claims to be WebP', async (t) => {
  const paths = [];
  let open = 0;
  let peak = 0;
  const server = createServer(async (req, res) => {
    paths.push(req.url);
    peak = Math.max(peak, ++open);
    await sleep(5);
    open--;
    res.setHeader('Content-Type', 'image/webp');
    res.end('not the thumbnail');
  });
  server.listen(0, '127.0.0.1');
  t.after(() => server.close());
  await once(server, 'listening');
  const url = 'http://127.0.0.1:' + server.address().port;
  await assert.rejects(thumbnails(url, 'trial'), /thumbnail bytes/);
  const expected = Array.from({ length: 25 }, (_, i) => '/api/documents/' + (i + 1) + '/thumb/');
  assert.deepEqual(paths.sort(), expected.sort());
  assert.ok(peak >= 2 && peak <= 6);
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

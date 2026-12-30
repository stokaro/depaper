import assert from 'node:assert/strict';
import test from 'node:test';
import { measure, measureBoth, samples, verifySource } from './imports.mjs';

const bytes = Buffer.from('sample PDF');
const task = { task_id: 'trial', status: 'success', related_document_ids: [1001] };
const labels = Array.from({ length: 10 }, (_, i) => 48230 + i);
const scan = { id: 1001, page_count: 10, content: 'Greenhouse inspection ' + labels.join(' ') };
const letter = { id: 1001, page_count: 1, content: 'Orchard delivery\nTwo crates of apples' };
const page = (item) => ({ count: 1, results: [item] });

function trial(sample, doc, { job = page(task), original = bytes, result = page(doc), wait = false } = {}) {
  let tasks = 0;
  let searches = 0;
  async function call(path, form) {
    if (path === 'documents/post_document/') {
      const file = form.get('document');
      assert.equal(file.name, sample.name);
      assert.equal(file.type, 'application/pdf');
      assert.deepEqual(Buffer.from(await file.arrayBuffer()), bytes);
      return 'trial';
    }
    assert.equal(form, undefined);
    if (path === 'tasks/?task_id=trial') {
      if (wait && !tasks++) return page({ task_id: 'trial', status: 'pending' });
      return job;
    }
    if (path === 'documents/1001/') return doc;
    if (path === 'documents/1001/download/?original=true') return original;
    if (path === 'documents/?query=' + encodeURIComponent('"' + sample.phrase + '"')) {
      if (wait && !searches++) return { count: 0, results: [] };
      return result;
    }
    throw new Error('Unexpected request ' + path);
  }
  return measure(call, sample, bytes);
}

test('time the upload and task separately, then wait for search', async () => {
  const { accepted, finished } = await trial(samples[0], letter, { wait: true });
  assert.ok(accepted >= 0 && finished >= accepted + 80);
  await trial(samples[1], scan);
});

test('reject other files, failed jobs, missing pages or words and incorrect downloads', async () => {
  for (const sample of samples) assert.throws(() => verifySource(sample, bytes), /sample PDF/);
  for (const job of [
    page({ ...task, status: 'failure' }),
    page({ ...task, task_id: 'other' }),
    page({ ...task, related_document_ids: [] }),
    { count: 0, results: [] },
  ]) await assert.rejects(trial(samples[0], letter, { job }), /task/);
  for (const bad of [
    { ...scan, page_count: 9 },
    { ...scan, content: scan.content.replace('48234', '48233') },
    { ...scan, content: scan.content.replace('48239', '482390') },
    { ...scan, id: 1002 },
  ]) await assert.rejects(trial(samples[1], bad), /document/);
  await assert.rejects(trial(samples[0], letter, { original: Buffer.from('changed') }), /original/);
  await assert.rejects(trial(samples[0], letter, { result: page({ ...letter, id: 1002 }) }), /search/);
});

test('the two imports add new documents and preserve both originals', async () => {
  async function run({ ids = [1001, 1002], counts = [1001, 1002], lose = false } = {}) {
    let n = -1;
    const files = [Buffer.from('first PDF'), Buffer.from('second PDF')];
    async function call(path) {
      if (path === 'documents/post_document/') {
        n++;
        return 'trial';
      }
      const doc = { ...[letter, scan][n], id: ids[n] };
      if (path === 'tasks/?task_id=trial') return page({ ...task, related_document_ids: [ids[n]] });
      if (path === 'documents/?ordering=id&page_size=1') return { count: counts[n], results: [{ id: 1 }] };
      if (path === 'documents/' + ids[n] + '/') return doc;
      if (path.startsWith('documents/?query=')) return page(doc);
      if (path === 'documents/' + ids[n] + '/download/?original=true') return files[n];
      if (n === 1 && path === 'documents/1001/download/?original=true') return files[lose ? 1 : 0];
      throw new Error('Unexpected request ' + path);
    }
    return measureBoth(call, 1000, files);
  }
  assert.equal((await run()).length, 2);
  await assert.rejects(run({ ids: [1000, 1001] }), /new document/);
  await assert.rejects(run({ ids: [1001, 1001] }), /new document/);
  for (const counts of [[1000, 1002], [1001, 1001]]) {
    await assert.rejects(run({ counts }), /count/);
  }
  await assert.rejects(run({ lose: true }), /original/);
});

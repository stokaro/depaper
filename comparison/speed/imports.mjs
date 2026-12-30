import { createHash } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { setTimeout as sleep } from 'node:timers/promises';
import { checkPage, signIn } from './lists.mjs';

// Only the two invented files from the import_pdfs example can enter a trial.
export const samples = [
  { name: 'delivery.pdf', pages: 1, phrase: 'Orchard delivery',
    digest: '45f10253ad664790646d0b86677dc6863ddb325c98c5d619a01f377f18a97912' },
  { name: 'inspection.pdf', pages: 10, phrase: 'Greenhouse inspection',
    digest: 'ae054fb61615f05221eb4d7ab41fffc39830f5ef5d60628c7a802f614d78a692' },
];

export function verifySource(sample, bytes) {
  if (createHash('sha256').update(bytes).digest('hex') !== sample.digest) {
    throw new Error('Expected the sample PDF ' + sample.name);
  }
}

function checkDocument(doc, sample, id) {
  if (doc.id !== id || doc.page_count !== sample.pages || typeof doc.content !== 'string' ||
      !doc.content.replaceAll(/\s+/g, ' ').includes(sample.phrase)) {
    throw new Error('Unexpected document or page count for ' + sample.name);
  }
  if (sample.pages > 1) {
    const rooms = doc.content.match(/\b4823[0-9]\b/g) ?? [];
    if (rooms.length !== 10 || rooms.some((room, i) => Number(room) !== 48230 + i)) {
      throw new Error('Missing or misplaced room in the scanned document');
    }
  }
}

export async function measure(call, sample, bytes) {
  const form = new FormData();
  form.set('document', new Blob([bytes], { type: 'application/pdf' }), sample.name);
  const start = performance.now();
  const task = await call('documents/post_document/', form);
  const accepted = performance.now() - start;
  if (typeof task !== 'string' || !task) throw new Error('Missing import task');
  let id;
  while (performance.now() - start < 300000) {
    const page = await call('tasks/?task_id=' + encodeURIComponent(task));
    const job = page.results[0];
    if (page.count !== 1 || page.results.length !== 1 || job.task_id !== task) {
      throw new Error('Unexpected import task');
    }
    if (job.status === 'success') {
      const ids = job.related_document_ids;
      if (!Array.isArray(ids) || ids.length !== 1 || !Number.isSafeInteger(ids[0]) || ids[0] < 1) {
        throw new Error('Import task did not identify one document');
      }
      id = ids[0];
      break;
    }
    if (!['pending', 'started'].includes(job.status)) throw new Error('Import task failed');
    await sleep(100);
  }
  if (!id) throw new Error('Import task timed out');
  const finished = performance.now() - start;
  const path = 'documents/' + id + '/';
  checkDocument(await call(path), sample, id);
  const original = await call(path + 'download/?original=true');
  if (!bytes.equals(original)) throw new Error('The original changed');
  const deadline = performance.now() + 180000;
  while (performance.now() < deadline) {
    const hits = await call('documents/?query=' + encodeURIComponent('"' + sample.phrase + '"'));
    if (hits.count === 1 && hits.results.length === 1 && hits.results[0].id === id) {
      checkDocument(hits.results[0], sample, id);
      return { id, accepted, finished };
    }
    if (hits.count !== 0 || hits.results.length) throw new Error('Incorrect search result');
    await sleep(250);
  }
  throw new Error('The uploaded document never appeared in search');
}

export async function measureBoth(call, count, files) {
  const rows = [];
  const ids = new Set();
  for (const [index, sample] of samples.entries()) {
    const { id, accepted, finished } = await measure(call, sample, files[index]);
    if (id <= count || ids.has(id)) throw new Error('Expected a new document for ' + sample.name);
    ids.add(id);
    const page = await call('documents/?ordering=id&page_size=1');
    if (page.count !== count + ids.size) throw new Error('Unexpected document count after upload');
    rows.push([count, sample.name, accepted.toFixed(2), finished.toFixed(2)]);
  }
  // The second import must not replace the first file.
  for (const [index, id] of [...ids].entries()) {
    const original = await call('documents/' + id + '/download/?original=true');
    if (!files[index].equals(original)) throw new Error('The original changed after both uploads');
  }
  return rows;
}

if (import.meta.main) {
  const count = Number(process.argv[2]);
  const { url, token, admin, request } = await signIn(1000);
  checkPage(await request('documents/?ordering=id&page_size=25', 'GET', undefined, token), count, admin);
  async function call(path, form) {
    if (!form && !path.endsWith('download/?original=true')) return request(path, 'GET', undefined, token);
    const response = await fetch(url + '/api/' + path, {
      method: form ? 'POST' : 'GET', body: form, redirect: 'error',
      headers: { Accept: 'application/json; version=10', Authorization: 'Token ' + token },
      signal: AbortSignal.timeout(30000),
    });
    if (response.status !== 200) throw new Error(path + ' returned HTTP ' + response.status);
    return form ? response.json() : Buffer.from(await response.arrayBuffer());
  }
  const files = [];
  for (const sample of samples) {
    const bytes = await readFile('/tmp/' + sample.name);
    verifySource(sample, bytes);
    files.push(bytes);
  }
  const rows = await measureBoth(call, count, files);
  console.log('| Documents | PDF | Accepted (ms) | Finished (ms) |');
  console.log('| ---: | --- | ---: | ---: |');
  for (const row of rows) console.log('| ' + row.join(' | ') + ' |');
}

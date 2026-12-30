import { createHash } from 'node:crypto';
import { setTimeout as sleep } from 'node:timers/promises';

const list = '/api/documents/?ordering=id&page_size=25';
const headers = { Accept: 'application/json; version=10' };

// The generator numbers originals from 1. Every tenth of the archive
// ends with a document that the second account may read.
export function checkPage(page, count, user) {
  const restricted = user === 'sample-reader';
  const visible = restricted ? 10 : count;
  checkLetters(page, visible, (i) => (i + 1) * (restricted ? count / 10 : 1));
}

function checkLetters(page, count, idAt) {
  if (page.count !== count || !Array.isArray(page.results) || page.results.length !== Math.min(25, count)) {
    throw new Error('Unexpected number of sample documents');
  }
  for (const [index, document] of page.results.entries()) {
    const id = idAt(index);
    const number = String(id).padStart(7, '0');
    if (document.id !== id || !document.title.endsWith(' ' + number) ||
        !document.content.trimEnd().endsWith('\nReference ' + number)) {
      throw new Error('Expected the sample letter with reference ' + number);
    }
  }
}

// Derive the answer from the generator, independently of the two servers.
// The first tag cycles from 1 to 10. Every month has 28 days in the sample.
export function queries(count) {
  const ids = [];
  for (let id = 101; id <= count; id++) {
    const i = id - 1;
    if (i % 10 < 3 && Math.floor(i / 28) % 12 > 0 && String(id).includes('6')) ids.push(id);
  }
  return [
    {
      name: 'Five filters',
      path: list + '&owner__id=1&tags__id__in=1,2,3&created__date__gte=2024-02-01' +
        '&archive_serial_number__gt=100&original_filename__icontains=6',
      check: (page) => checkLetters(page, ids.length, (index) => ids[index]),
    },
    {
      name: 'Full text',
      path: '/api/documents/?query=%22Reference%200000427%22&page_size=25',
      check: (page) => checkLetters(page, 1, () => 427),
    },
    {
      name: 'Autocomplete',
      path: '/api/search/autocomplete/?term=referen&limit=10',
      check(words) {
        if (!Array.isArray(words) || words.length > 10 ||
            !words.every((word) => typeof word === 'string') ||
            !words.some((word) => word.toLowerCase() === 'reference')) {
          throw new Error('Expected the word Reference in autocomplete');
        }
      },
    },
  ];
}

export async function measure(url, token, count, user, samples = 21) {
  return time(url + list, token, samples, (page) => checkPage(page, count, user));
}

async function bytes(url, options, signal) {
  const response = await fetch(url, { headers: options, redirect: 'error', signal });
  if (response.status !== 200) throw new Error('Request returned HTTP ' + response.status);
  return response.arrayBuffer();
}

function time(url, token, samples, check) {
  const options = { ...headers, Authorization: 'Token ' + token };
  return repeat(samples, (signal) => bytes(url, options, signal),
    (body) => check(JSON.parse(new TextDecoder().decode(body))));
}

// Load the first page with at most six outstanding requests. Check the
// digest of the generator's thumbnails/0000001.webp through 0000025.webp
// in document order, regardless of which request finished first.
export function thumbnails(url, token) {
  const options = { ...headers, Authorization: 'Token ' + token };
  const paths = Array.from({ length: 25 }, (_, i) => url + '/api/documents/' + (i + 1) + '/thumb/');
  return repeat(21, async (signal) => {
    const files = [];
    const remaining = paths.entries();
    async function load() {
      for (const [index, path] of remaining) files[index] = await bytes(path, options, signal);
    }
    await Promise.all(Array.from({ length: 6 }, load));
    return files;
  }, (files) => {
    const hash = createHash('sha256');
    for (const file of files) hash.update(new Uint8Array(file));
    if (hash.digest('hex') !== '55d9361d745c2497a1c86ff95fae50f6d8a05b260cd61e678ec891808e61f33d') {
      throw new Error('Unexpected thumbnail bytes on the first page');
    }
  });
}

async function repeat(samples, request, check) {
  const times = [];
  for (let i = -3; i < samples; i++) {
    const signal = AbortSignal.timeout(30000);
    const start = performance.now();
    const body = await request(signal);
    const elapsed = performance.now() - start;
    check(body);
    if (i >= 0) times.push(elapsed);
  }
  times.sort((a, b) => a - b);
  return { median: times[Math.floor(samples / 2)], p95: times[Math.ceil(samples * 0.95) - 1] };
}

// A shared runner may have one slow request. Use the median for the alarm.
export function slow({ median }, count, user) {
  return (count === 1000 && median >= 180) ||
    (count === 100000 && user === 'sample-reader' && median >= 1000);
}

// The driver runs this client in the disposable server's network namespace.
// Never configure passwords on an installation at a caller-supplied address.
async function trial() {
  const count = Number(process.argv[2]);
  const password = process.env.TRIAL_PASSWORD;
  if (![1000, 20000, 100000].includes(count) || !password) throw new Error('Missing trial settings');
  const url = 'http://127.0.0.1:8000';
  for (let attempt = 0; ; attempt++) {
    const ready = await fetch(url + '/', { redirect: 'manual', signal: AbortSignal.timeout(2000) })
      .then(async (response) => {
        await response.body?.cancel();
        return [200, 302].includes(response.status);
      }).catch(() => false);
    if (ready) break;
    if (attempt === 180) throw new Error('The trial server did not start');
    await sleep(1000);
  }
  async function request(path, method, data, token) {
    const response = await fetch(url + '/api/' + path, {
      method, redirect: 'error', signal: AbortSignal.timeout(30000),
      headers: { ...headers, 'Content-Type': 'application/json',
        ...(token && { Authorization: 'Token ' + token }) },
      body: JSON.stringify(data),
    });
    if (response.status !== 200) throw new Error(path + ' returned HTTP ' + response.status);
    return response.json();
  }
  async function login(username) {
    const { token } = await request('token/', 'POST', { username, password });
    if (!token) throw new Error('Cannot sign in to the trial');
    return token;
  }
  const admin = 'sample-admin';
  const token = await login(admin);
  const users = await request('users/', 'GET', undefined, token);
  if (users.count !== 3) throw new Error('Expected only the three trial accounts');
  const accounts = new Map([[admin, token]]);
  for (const username of ['sample-owner', 'sample-reader']) {
    const user = users.results.find((item) => item.username === username);
    if (!user || user.is_superuser || !Number.isInteger(user.id)) throw new Error('Missing ' + username);
    await request('users/' + user.id + '/', 'PATCH', { password }, token);
    accounts.set(username, await login(username));
  }
  console.log('| Documents | Account | Median (ms) | p95 (ms) |');
  console.log('| ---: | --- | ---: | ---: |');
  for (const [user, key] of accounts) {
    const result = await measure(url, key, count, user);
    console.log('| %d | %s | %s | %s |', count, user, result.median.toFixed(2), result.p95.toFixed(2));
    if (process.argv[3] === 'check' && slow(result, count, user)) {
      console.error('First document page is slow for ' + user);
      process.exitCode = 1;
    }
  }
  console.log('\n| Documents | Administrator request | Median (ms) | p95 (ms) |');
  console.log('| ---: | --- | ---: | ---: |');
  for (const { name, path, check } of queries(count)) {
    const result = await time(url + path, token, 21, check);
    console.log('| %d | %s | %s | %s |', count, name, result.median.toFixed(2), result.p95.toFixed(2));
  }
  const page = await thumbnails(url, token);
  console.log('| %d | Thumbnails | %s | %s |', count, page.median.toFixed(2), page.p95.toFixed(2));
}

if (import.meta.main) await trial();

import { setTimeout as sleep } from 'node:timers/promises';

const list = '/api/documents/?ordering=id&page_size=25';
const headers = { Accept: 'application/json; version=10' };

// The generator numbers originals from 1. Every tenth of the archive
// ends with a document that the second account may read.
export function checkPage(page, count, user) {
  const restricted = user === 'sample-reader';
  const visible = restricted ? 10 : count;
  if (page.count !== visible || page.results.length !== Math.min(25, visible)) {
    throw new Error('Unexpected document count for ' + user);
  }
  for (const [index, document] of page.results.entries()) {
    const id = (index + 1) * (restricted ? count / 10 : 1);
    const number = String(id).padStart(7, '0');
    if (document.id !== id || !document.title.endsWith(' ' + number) ||
        !document.content.trimEnd().endsWith('\nReference ' + number)) {
      throw new Error('Expected the sample letter with reference ' + number);
    }
  }
}

export async function measure(url, token, count, user, samples = 21) {
  const times = [];
  const options = { ...headers, Authorization: 'Token ' + token };
  for (let i = -3; i < samples; i++) {
    const signal = AbortSignal.timeout(30000);
    const start = performance.now();
    const response = await fetch(url + list, { headers: options, redirect: 'error', signal });
    if (response.status !== 200) throw new Error('List returned HTTP ' + response.status);
    const body = await response.arrayBuffer();
    const elapsed = performance.now() - start;
    checkPage(JSON.parse(new TextDecoder().decode(body)), count, user);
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
}

if (import.meta.main) await trial();

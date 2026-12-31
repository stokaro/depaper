import { writeFile } from 'node:fs/promises';
import { text } from 'node:stream/consumers';
import { setTimeout as sleep } from 'node:timers/promises';
import { checkLetters, checkPage, signIn } from './lists.mjs';

export function elapsed(started, end) {
  const ms = end - Date.parse(started);
  if (!Number.isSafeInteger(ms) || ms < 0) throw new Error('Invalid startup time');
  return ms;
}

export function finish(page, count, clock = Date.now) {
  checkPage(page, count, 'sample-admin');
  return clock();
}

function usage(value) {
  function mib(value) {
    const match = /^(\d+(?:\.\d+)?)(KiB|MiB|GiB)$/.exec(value);
    const units = { KiB: 1 / 1024, MiB: 1, GiB: 1024 };
    return match && Number(match[1]) * units[match[2]];
  }
  const parts = value.split(' / ');
  const used = mib(parts[0]);
  if (parts.length !== 2 || mib(parts[1]) !== 4096 || !(used > 0 && used <= 4096)) {
    throw new Error('Invalid memory reading or limit');
  }
  return used;
}

export function memory(samples) {
  if (samples.length !== 3) throw new Error('Expected three memory readings');
  return samples.map(usage).sort((a, b) => a - b)[1];
}

export function restore(started, finished, samples) {
  const ms = elapsed(started, Date.parse(finished));
  if (!ms) throw new Error('Invalid restore time');
  let peak = 0;
  let count = 0;
  let stopped = false;
  // Docker also writes its cursor and erase commands to redirected output.
  for (const line of samples.replaceAll(/\x1b\[[HJK]/g, '').split('\n')) {
    if (!line) continue;
    if (line === '0B / 0B' || line === '-- / --') {
      // Docker can report an inactive container before or after a run.
      stopped = count > 0;
      continue;
    }
    if (stopped) throw new Error('Memory sampling stopped during the restore');
    peak = Math.max(peak, usage(line));
    count++;
  }
  if (!count) throw new Error('No memory samples during restore');
  return { ms, peak, count };
}

export async function rebuilt(request, token, count, started, finished) {
  const ms = elapsed(started, Date.parse(finished));
  if (!ms || !count) throw new Error('Invalid rebuild time or empty archive');
  const get = (path) => request('documents/?' + path + '&page_size=25', 'GET', undefined, token);
  checkPage(await get('ordering=id'), count, 'sample-admin');
  for (const id of [1, count / 2, count]) {
    const phrase = '"Reference ' + String(id).padStart(7, '0') + '"';
    const matches = await get('query=' + encodeURIComponent(phrase));
    checkLetters(matches, 1, () => id);
  }
  return ms;
}

export async function startupRequest(url, options, deadline) {
  for (;;) {
    const left = Math.ceil(deadline - performance.now());
    if (left <= 0) throw new Error('The first API request timed out');
    const signal = AbortSignal.timeout(Math.min(left, 30000));
    const response = await fetch(url, { ...options, signal });
    if (![502, 503, 504].includes(response.status)) return response;
    await response.body?.cancel();
    await sleep(100);
  }
}

if (import.meta.main) {
  const [, , mode, size, phase, started, end, ...samples] = process.argv;
  const count = Number(size);
  if (![0, 1000, 20000, 100000].includes(count)) throw new Error('Missing trial size');
  if (mode === 'report') {
    console.log('| %d | %s | %d | %s |', count, phase, elapsed(started, Number(end)), memory(samples).toFixed(2));
  } else if (mode === 'restore') {
    const data = await text(process.stdin);
    const result = restore(started, end, data);
    console.log('\n| Documents | Restore (ms) | Highest reading (MiB) | Samples |');
    console.log('| ---: | ---: | ---: | ---: |');
    console.log('| %d | %d | %s | %d |', count, result.ms, result.peak.toFixed(2), result.count);
  } else if (mode === 'start' || mode === 'index') {
    if (mode === 'start') await writeFile('/tmp/ready', '');
    const deadline = performance.now() + 180000;
    const { request, token } = await signIn(25, (url, opts) => startupRequest(url, opts, deadline));
    if (mode === 'index') {
      const duration = await rebuilt(request, token, count, started, end);
      console.log('| Documents | Rebuild (ms) |');
      console.log('| ---: | ---: |');
      console.log('| %d | %d |', count, duration);
    } else {
      const page = await request('documents/?ordering=id&page_size=25', 'GET', undefined, token);
      console.log(finish(page, count));
    }
  } else {
    throw new Error('Unknown trial mode');
  }
}

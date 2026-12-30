import { writeFile } from 'node:fs/promises';
import { setTimeout as sleep } from 'node:timers/promises';
import { checkPage, signIn } from './lists.mjs';

export function elapsed(started, end) {
  const ms = end - Date.parse(started);
  if (!Number.isSafeInteger(ms) || ms < 0) throw new Error('Invalid startup time');
  return ms;
}

export function finish(page, count, clock = Date.now) {
  checkPage(page, count, 'sample-admin');
  return clock();
}

export function memory(samples) {
  if (samples.length !== 3) throw new Error('Expected three memory readings');
  const units = { KiB: 1 / 1024, MiB: 1, GiB: 1024 };
  function mib(value) {
    const match = /^(\d+(?:\.\d+)?)(KiB|MiB|GiB)$/.exec(value);
    return match && Number(match[1]) * units[match[2]];
  }
  const readings = samples.map((value) => {
    const parts = value.split(' / ');
    const used = mib(parts[0]);
    if (parts.length !== 2 || mib(parts[1]) !== 4096 || !(used > 0 && used <= 4096)) {
      throw new Error('Invalid memory reading or limit');
    }
    return used;
  });
  return readings.sort((a, b) => a - b)[1];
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
  } else if (mode === 'start') {
    await writeFile('/tmp/ready', '');
    const deadline = performance.now() + 180000;
    const { request, token } = await signIn(25, (url, opts) => startupRequest(url, opts, deadline));
    const page = await request('documents/?ordering=id&page_size=25', 'GET', undefined, token);
    console.log(finish(page, count));
  } else {
    throw new Error('Unknown trial mode');
  }
}

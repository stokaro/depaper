// Pair the Markdown tables printed by run.sh. A partial trial is not a result.
import { execFileSync } from 'node:child_process';

function measurements(count, mode, output) {
  const rows = output.split(/\r?\n/).filter(line => /^\|\s*\d/.test(line))
    .map(line => line.split('|').slice(1, -1).map(cell => cell.trim()));
  const result = [];
  function row(name, width) {
    const cells = rows.shift();
    if (cells?.shift() !== String(count) || (name && cells.shift() !== name) ||
        cells.length !== width || cells.some(cell => !/^\d+(\.\d+)?$/.test(cell) || !Number.isFinite(Number(cell)))) {
      throw new Error('Invalid result for ' + count + ' ' + mode + ' ' + name);
    }
    return cells;
  }
  if (mode === '--startup') {
    for (const phase of ['first', 'restart']) {
      const [time, idle] = row(phase, 2);
      result.push([phase + ' ready (ms)', time], [phase + ' idle (MiB)', idle, 4]);
    }
    if (count) {
      const [time, peak, samples] = row('', 3);
      if (!(Number(samples) > 0)) throw new Error('No memory samples');
      result.push(['Restore (ms)', time], ['Restore peak sample (MiB)', peak]);
    }
  } else if (mode === '--bulk') {
    for (const request of ['sample-admin', 'sample-owner', 'sample-reader',
      'Five filters', 'Full text', 'Autocomplete', 'Thumbnails']) {
      result.push([request + ' median (ms)', row(request, 2)[0]]);
    }
    result.push(['Bulk median (ms)', row('', 4)[3]]);
  } else if (mode === '--index') {
    result.push(['Rebuild (ms)', row('', 1)[0]]);
  } else {
    for (const pdf of ['delivery.pdf', 'inspection.pdf']) {
      const [accepted, finished] = row(pdf, 2);
      result.push([pdf + ' accepted (ms)', accepted], [pdf + ' finished (ms)', finished]);
    }
  }
  if (rows.length) throw new Error('Extra results for ' + mode);
  return result;
}

export function compare(count, run) {
  const modes = count ? ['--startup', '--bulk', '--index', '--import'] : ['--startup'];
  return modes.flatMap(mode => {
    const reference = measurements(count, mode, run(true, mode));
    const depaper = measurements(count, mode, run(false, mode));
    return reference.map(([name, before, factor = 1], index) => {
      const after = depaper[index][1];
      const target = Number(after) * factor <= Number(before) ? 'Reached' : 'Missed';
      return '| ' + [count, name, before, after, target].join(' | ') + ' |';
    });
  });
}

if (import.meta.main) {
  const [context, image, size] = process.argv.slice(2);
  const sizes = ['0', '1000', '20000', '100000'];
  if (!context || !image || image === 'reference' || image.startsWith('-') ||
      process.argv.length > 5 || (size !== undefined && !sizes.includes(size))) {
    throw new Error('Pass a Docker context, a Depaper image and optionally a sample size');
  }
  console.log('| Documents | Measurement | Reference | Depaper | Target |');
  console.log('| ---: | --- | ---: | ---: | --- |');
  for (const count of size === undefined ? sizes : [size]) {
    const table = compare(Number(count), (reference, mode) => {
      const server = reference ? 'reference' : image;
      console.error('Measuring', server, count, mode);
      const env = { ...process.env };
      if (count === '100000') env.DEPAPER_RESTORE_SAMPLING ??= 'poll';
      return execFileSync('bash', ['comparison/speed/run.sh', context, server, count, mode],
        { env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
    });
    console.log(table.join('\n'));
  }
}

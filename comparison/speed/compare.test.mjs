import assert from 'node:assert/strict';
import test from 'node:test';
import { compare } from './compare.mjs';

const startup = (ram) => `| 1000 | first | 78 | ${ram} |
| 1000 | restart | 61 | 22 |
| 1000 | 4100 | 77.00 | 2 |`;
const bulk = ['sample-admin', 'sample-owner', 'sample-reader', 'Five filters',
  'Full text', 'Autocomplete', 'Thumbnails'].map(name => `| 1000 | ${name} | 8 | 12 |\n`).join('') +
  '| 1000 | 130 | 110 | 100 | 110 |';
const input = {
  '--bulk': bulk,
  '--startup': startup(50),
  '--index': '| 1000 | 170 |',
  '--import': '| 1000 | delivery.pdf | 18 | 450 |\n| 1000 | inspection.pdf | 30 | 3000 |',
};

test('a pair uses the same sample and the right unit and target for each measurement', () => {
  const calls = [];
  const table = compare(1000, (reference, mode) => {
    calls.push([reference, mode]);
    if (reference) return input[mode];
    if (mode === '--startup') return startup(12.5);
    if (mode === '--index') return '| 1000 | 171 |';
    return input[mode];
  });
  assert.equal(calls.length, 8);
  for (const mode of Object.keys(input)) {
    assert.deepEqual(calls.filter(pair => pair[1] === mode), [[true, mode], [false, mode]]);
  }
  assert.equal(table.length, 19);
  assert.ok(table.includes('| 1000 | first idle (MiB) | 50 | 12.5 | Reached |'));
  assert.ok(table.includes('| 1000 | restart idle (MiB) | 22 | 22 | Missed |'));
  assert.ok(table.includes('| 1000 | Restore peak sample (MiB) | 77.00 | 77.00 | Reached |'));
  assert.ok(table.includes('| 1000 | Rebuild (ms) | 170 | 171 | Missed |'));
  assert.ok(table.includes('| 1000 | Bulk median (ms) | 110 | 110 | Reached |'));
  assert.ok(table.includes('| 1000 | sample-reader median (ms) | 8 | 8 | Reached |'));
  assert.ok(table.includes('| 1000 | inspection.pdf finished (ms) | 3000 | 3000 | Reached |'));
});

test('an empty database only measures startup and memory', () => {
  const rows = compare(0, (_, mode) => {
    assert.equal(mode, '--startup');
    return '| 0 | first | 180 | 25 |\n| 0 | restart | 35 | 23 |';
  });
  assert.equal(rows.length, 4);
});

test('missing, duplicate, nonnumeric or mismatched results stop the comparison', () => {
  for (const bad of ['', bulk + '\n' + bulk, bulk.replace('8', 'NaN'),
    bulk.replace('1000', '20000'), bulk.replace('Full text', 'Different')]) {
    assert.throws(() => compare(1000, (reference, mode) =>
      !reference && mode === '--bulk' ? bad : input[mode]));
  }
  assert.throws(() => compare(1000, () => { throw new Error('trial failed'); }), /trial failed/);
});

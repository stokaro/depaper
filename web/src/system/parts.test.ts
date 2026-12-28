import { describe, expect, it } from 'vitest';
import { systemStatus } from '../../dev/status.ts';
import { groupsOf, reportOf, type SystemStatus, worstOf } from './parts.ts';

const good = (): SystemStatus => {
  const status = systemStatus();
  status.tasks.classifier_status = 'OK';
  status.tasks.sanity_check_status = 'OK';
  status.depaper.folders = status.depaper.folders.map((folder) => ({ ...folder, status: 'OK' }));
  return status;
};

describe('the mark of the server', () => {
  it('is the worst state of all parts', () => {
    expect(worstOf(good(), true)).toBe('OK');
    expect(worstOf(good(), false)).toBe('WARNING');
    const full = good();
    full.depaper.folders = full.depaper.folders.map((folder) => ({ ...folder, status: 'ERROR' }));
    expect(worstOf(full, false)).toBe('ERROR');
    const missing = good();
    missing.depaper.programs = [{ name: 'qpdf', status: 'ERROR', error: 'It is missing.' }];
    expect(worstOf(missing, true)).toBe('ERROR');
  });

  it('is good without a function that this server does not have', () => {
    const status = good();
    status.tasks.index_status = 'DISABLED';
    expect(worstOf(status, true)).toBe('OK');
  });
});

it('a folder that only gives files has no space, and an unknown one is left out', () => {
  const status = good();
  const [data] = status.depaper.folders;
  if (data) status.depaper.folders.push({ ...data, name: 'new' });
  const { folders } = groupsOf(status, true);
  expect(folders.map(({ name, space }) => [name, !!space])).toEqual([
    ['part-data', true],
    ['part-media', true],
    ['part-scratch', true],
    ['part-consumption', false],
  ]);
});

it('the report has everything of the server and the connection of this page', () => {
  const status = systemStatus();
  expect(JSON.parse(reportOf(status, true))).toEqual({ ...status, live_connection: 'OK' });
});

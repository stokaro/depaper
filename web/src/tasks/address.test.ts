import { describe, expect, it } from 'vitest';
import {
  filtersFrom,
  groupFrom,
  hasFilters,
  parametersOf,
  withFilters,
  withGroup,
  withoutTaskNumber,
} from './address.ts';

const address = (query: string) => new URLSearchParams(query);

describe('the address of the tasks', () => {
  it('has the filters, and an unknown place or group counts as none', () => {
    expect(filtersFrom(address('type=mail_fetch&source=scheduled&text= rent &in=result'))).toEqual({
      type: 'mail_fetch',
      source: 'scheduled',
      text: 'rent',
      place: 'result',
    });
    expect(filtersFrom(address('in=nowhere&type='))).toMatchObject({ type: undefined, place: 'name' });
    expect([groupFrom(address('show=completed')), groupFrom(address('show=x'))]).toEqual([
      'completed',
      undefined,
    ]);
    expect(hasFilters(filtersFrom(address('in=id&show=completed')))).toBe(false);
  });

  it('begins with the first page after another filter or another group', () => {
    const start = address('show=completed&page=3&text=rent&other=1');
    expect(String(withFilters(start, { type: 'mail_fetch' }))).toBe(
      'show=completed&other=1&type=mail_fetch&text=rent',
    );
    expect(String(withFilters(start, { text: '' }))).toBe('show=completed&other=1');
    expect(String(withGroup(start, 'in_progress'))).toBe('text=rent&other=1&show=in_progress');
    expect(String(withGroup(start, undefined))).toBe('text=rent&other=1');
  });

  it('turns the number of a task from another program into a filter', () => {
    const next = withoutTaskNumber(address('task_id=ab-1&show=completed'));
    expect(String(next)).toBe('in=id&text=ab-1');
    // The first request has the filter already.
    expect(filtersFrom(address('task_id=ab-1'))).toEqual(filtersFrom(address(String(next))));
    expect(String(withoutTaskNumber(address('task_id=')))).toBe('');
    expect(withoutTaskNumber(address('text=ab-1'))).toBeUndefined();
  });
});

describe('the parameters for the server', () => {
  it('leave out dismissed tasks, except for the search for one number', () => {
    expect(parametersOf(filtersFrom(address('')))).toEqual({ acknowledged: false });
    expect(parametersOf(filtersFrom(address('in=id')))).toEqual({ acknowledged: false });
    expect(parametersOf(filtersFrom(address('in=id&text=ab-1')))).toEqual({ task_id: 'ab-1' });
  });

  it('have the text at its place', () => {
    const query = 'type=mail_fetch&source=scheduled&text=rent';
    const common = { acknowledged: false, task_type: 'mail_fetch', trigger_source: 'scheduled' };
    expect(parametersOf(filtersFrom(address(query)))).toEqual({ ...common, name: 'rent' });
    expect(parametersOf(filtersFrom(address(`${query}&in=result`)))).toEqual({ ...common, result: 'rent' });
  });
});

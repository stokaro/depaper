import { expect, it } from 'vitest';
import { filtersFrom } from '../list-address.ts';
import { readSharing, writeSharing } from './sharing.ts';

const read = (address: string) => readSharing(filtersFrom(new URLSearchParams(address)));

it.each([
  ['', 'all', [], false],
  ['owner__id=2', 'of', [2], false],
  ['owner__id__in=2,3', 'of', [2, 3], false],
  ['owner__id__none=2', 'not-of', [2], false],
  ['owner__id__none=2&owner__isnull=0', 'not-of', [2], true],
  ['shared_by__id=2,3', 'shared-by', [2, 3], false],
  ['shared_by__id=2', 'shared-by', [2], false],
  ['owner__isnull=1', 'nobody', [], false],
  ['owner__isnull=0', 'all', [], true],
] as const)('reads and writes the same: %s', (address, kind, users, hidesUnowned) => {
  const { choice, names } = read(address);
  expect(choice).toEqual({ kind, users, hidesUnowned });
  expect(decodeURIComponent(new URLSearchParams(writeSharing(choice)).toString())).toBe(address);
  expect(names.toSorted()).toEqual([...new URLSearchParams(address).keys()].toSorted());
});

it('leaves what it cannot show to the page', () => {
  expect(read('owner__id=anna')).toEqual({
    choice: { kind: 'all', users: [], hidesUnowned: false },
    names: [],
  });
  // One owner and "no owner" together find nothing. The page shows both, and the user can take one away.
  expect(read('owner__id=2&owner__isnull=1').names).toEqual(['owner__id']);
});

it('hides documents without an owner only where some can be', () => {
  expect(writeSharing({ kind: 'of', users: [2], hidesUnowned: true })).toEqual({ owner__id: '2' });
  expect(writeSharing({ kind: 'nobody', users: [], hidesUnowned: true })).toEqual({ owner__isnull: '1' });
});

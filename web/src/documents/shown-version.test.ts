import { expect, test } from 'vitest';
import type { components } from '../api/schema.ts';
import { shownVersion } from './shown-version.ts';

const version = (id: number, version_index: number | null): components['schemas']['DocumentVersion'] => ({
  id,
  version_index,
  version_label: null,
  is_root: version_index === null,
  added: '2026-01-01T00:00:00Z',
  checksum: '',
  mime_type: 'application/pdf',
  has_archive_version: false,
});

test('the shown version is the newest one, and not the one with the highest ID', () => {
  const versions = [version(11, 2), version(12, 1), version(7, null)];
  expect(shownVersion({ id: 7, versions })).toBe(11);
  expect(shownVersion({ id: 7, versions: [version(7, null)] })).toBe(7);
  expect(shownVersion({ id: 7, versions: [] })).toBe(7);
});

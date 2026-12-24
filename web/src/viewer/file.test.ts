import { expect, test, vi } from 'vitest';
import type { components } from '../api/schema.ts';
import { displayOf, fileOf, keyOf, previewAddress } from './file.ts';

vi.hoisted(() => vi.stubGlobal('document', { baseURI: 'http://127.0.0.1/' }));

const version = (id: number, mime_type: string, has_archive_version = false) =>
  ({ id, mime_type, has_archive_version }) as components['schemas']['DocumentVersion'];
const first = { id: 7, title: 'Letter', mime_type: 'image/png', archived_file_name: 'letter.pdf' };

test('the file of a document is its newest version', () => {
  const versions = [version(12, 'text/plain'), version(7, 'image/png', true)];
  const file = fileOf({ ...first, root_document: null, versions });
  expect(file).toMatchObject({ id: 7, version: 12, type: 'text/plain', hasArchive: false });
  expect(displayOf(file)).toBe('text');
  expect(previewAddress(file)).toMatch(/\/api\/documents\/7\/preview\/\?version=12$/);
  const before = fileOf({ ...first, root_document: null, versions: versions.slice(1) });
  expect(displayOf(before)).toBe('pages');
  expect(keyOf(before)).not.toBe(keyOf(file));
});

test('a version in the trash is a file of its own', () => {
  // The document still has another one, which must not take its place.
  const file = fileOf({ ...first, id: 12, root_document: 7, versions: [version(7, 'text/plain')] });
  expect(file).toMatchObject({ id: 12, type: 'image/png', hasArchive: true });
  expect(previewAddress(file)).toMatch(/\/api\/documents\/12\/preview\/$/);
});

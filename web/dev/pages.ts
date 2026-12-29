/** Turning and joining documents of the synthetic archive. The new files go through the import, as on the server. */

import { randomUUID } from 'node:crypto';
import type { components } from '../src/api/schema.ts';
import { type Archive, completeDocument } from './archive.ts';
import type { Document } from './changes.ts';
import type { Imports } from './imports.ts';
import type { Trash } from './trash.ts';

type Schemas = components['schemas'];

export interface Work {
  /** Why nothing was changed, or not everything. */
  error?: string;
  /** What else the task of the operation says. */
  result?: object;
  page_failures?: object;
}

interface Around {
  archive: Archive;
  imports: Imports;
  trash: Trash;
  reader: number;
  /** Tells all pages that a document has changed. */
  tell: (document: Document) => void;
}

const pdf = 'application/pdf';
/** A document with this title makes the whole operation fail. */
const broken = 'Broken';
/** The file of a document with this title has a password. */
const locked = 'Locked';
/** With this title, the import of the joined file is slow, so that a test can change something meanwhile. */
const slow = 'Slow';

const newestOf = ({ versions, id }: Document) => versions[0]?.id ?? id;

const lastIndex = new WeakMap<Document, number>();

/** The document gets another file. The old one stays a version. */
export function addVersion(document: Document, type: string, hasArchive: boolean): void {
  const added = new Date().toISOString();
  const index = Math.max(lastIndex.get(document) ?? 0, document.versions[0]?.version_index ?? 0) + 1;
  lastIndex.set(document, index);
  const version = {
    id: 40_001 + document.id * 100 + index,
    is_root: false,
    version_index: index,
    version_label: null,
    added,
    checksum: randomUUID().replaceAll('-', '').repeat(2),
    mime_type: type,
    has_archive_version: hasArchive,
  };
  document.versions = [version, ...document.versions];
  document.modified = added;
}

/** The documents whose pages can be in a new file, and the reason for each other one. */
function sortOut(found: readonly Document[], takesArchive: boolean) {
  const canTakePart = ({ versions: [newest], mime_type, title }: Document) =>
    title !== locked &&
    ((newest?.mime_type ?? mime_type) === pdf || (takesArchive && newest?.has_archive_version === true));
  const left = found.filter((document) => !canTakePart(document));
  return {
    parts: found.filter(canTakePart),
    result: {
      left_out: left.map(({ id, title }) => ({
        document_id: id,
        reason: title === locked ? 'needs_password' : 'not_a_pdf',
      })),
      without_bookmarks: [],
    },
  };
}

const failure = (found: readonly Document[]): Work | undefined =>
  found.some(({ title }) => title === broken)
    ? { error: 'The disk is full. Nothing was changed.' }
    : undefined;

export function turn(found: Document[], { imports, reader, tell }: Around): Work {
  const failed = failure(found);
  if (failed) return failed;
  const { parts, result } = sortOut(found, false);
  for (const document of parts) {
    imports.take(`${document.id}_rotated.pdf`, reader, document, () => {
      addVersion(document, pdf, false);
      tell(document);
      return {};
    });
  }
  // Only for a turn, a file with a password is a failure.
  const closed = found.filter(({ title }) => title === locked).map(({ id }) => id);
  if (!closed.length) return { result: { ...result, failed: [] } };
  const failures = closed.map((document_id) => ({ document_id, reason: 'needs_password' }));
  const others = result.left_out.filter(({ document_id }) => !closed.includes(document_id));
  // Deliberately omit the numbers from the sentence. Only the lists can name these documents.
  return {
    error: 'Could not turn a file.',
    result: { failed: failures, left_out: others },
    page_failures: {
      failed: failures.slice(0, 20),
      partial: parts.length > 0,
      more: Math.max(failures.length - 20, 0),
    },
  };
}

export function join(
  found: Document[],
  { metadata_document_id, archive_fallback = false, delete_originals }: Schemas['MergeDocumentsRequest'],
  { archive, imports, trash, reader }: Around,
): Work {
  const failed = failure(found);
  if (failed) return failed;
  const { parts, result } = sortOut(found, archive_fallback);
  if (!parts.length) return { result };
  const like = found.find(({ id }) => id === metadata_document_id);
  const start = parts.some(({ title }) => title === slow) ? 'slow_' : '';
  const name = `${start}${parts.map(({ id }) => id).join('_')}_merged`;
  const highest = Math.max(...archive.documents.map(({ id }) => id));
  const document = completeDocument({
    ...(like && {
      correspondent: like.correspondent,
      document_type: like.document_type,
      storage_path: like.storage_path,
      tags: like.tags,
      custom_fields: like.custom_fields,
    }),
    id: Math.max(highest, 30_000) + 1,
    title: like ? `${like.title} (merged)` : name,
    created: like?.created ?? '2026-10-12',
    original_file_name: `${name}.pdf`,
    page_count: parts.reduce((sum, { page_count }) => sum + (page_count ?? 0), 0),
    content: parts.map(({ content }) => content).join('\n'),
  });
  const before = parts.map((part) => ({ part, version: newestOf(part), owner: part.owner }));
  imports.take(`${name}.pdf`, reader, document, () => {
    archive.documents.push(document);
    if (!delete_originals) return {};
    const reasons = before.map(({ part, version, owner }) => {
      if (newestOf(part) !== version) return 'other_version';
      return part.owner === owner ? undefined : 'no_right';
    });
    if (!reasons.some(Boolean)) {
      for (const part of parts) trash.add(part, reader);
      return {};
    }
    const kept = parts.map(({ id }, index) => ({
      document_id: id,
      reason: reasons[index] ?? 'other_document',
    }));
    return { originals_kept: kept };
  });
  return { result };
}

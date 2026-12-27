/** The numbers of the archive for the tests of the dashboard. */

import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';

export function statisticsOf(archive: Archive): components['schemas']['Statistics'] {
  const { documents, tags, correspondents, documentTypes, storagePaths } = archive;
  const inbox = tags.filter((tag) => tag.is_inbox_tag).map(({ id }) => id);
  const types = new Map<string, number>();
  for (const { mime_type } of documents) types.set(mime_type, (types.get(mime_type) ?? 0) + 1);
  return {
    documents_total: documents.length,
    documents_inbox: inbox.length
      ? documents.filter((one) => one.tags.some((tag) => inbox.includes(tag))).length
      : null,
    inbox_tag: inbox[0] ?? null,
    inbox_tags: inbox.length ? inbox : null,
    document_file_type_counts: [...types]
      .map(([mime_type, mime_type_count]) => ({ mime_type, mime_type_count }))
      .sort((one, other) => other.mime_type_count - one.mime_type_count),
    character_count: documents.reduce((sum, { content }) => sum + [...content].length, 0),
    character_count_is_complete: true,
    tag_count: tags.length,
    correspondent_count: correspondents.length,
    document_type_count: documentTypes.length,
    storage_path_count: storagePaths.length,
    current_asn: Math.max(0, ...documents.map((one) => one.archive_serial_number ?? 0)),
  };
}

import type { components } from '../src/api/schema.ts';
import type { Archive } from './archive.ts';

type Schemas = components['schemas'];

/** The day before this one, some days earlier. */
function daysBefore(day: string, days: number): string {
  const date = new Date(`${day}T12:00:00Z`);
  date.setUTCDate(date.getUTCDate() - days);
  return date.toISOString().slice(0, 10);
}

/**
 * Invented suggestions, the same ones each time. The date of the document is one of them, as it often is with the
 * real server. The first tag of the archive is the one for the inbox.
 */
export function suggestionsFor(
  { id, created }: Schemas['Document'],
  { correspondents, documentTypes, storagePaths, tags }: Archive,
): Schemas['Suggestions'] {
  const some = (items: { id: number }[], ...factors: number[]) => [
    ...new Set(factors.flatMap((factor) => items[(id * factor) % items.length]?.id ?? [])),
  ];
  return {
    correspondents: some(correspondents, 1, 7),
    document_types: some(documentTypes, 1),
    storage_paths: some(storagePaths, 3),
    tags: some(tags.slice(1), 1, 3, 5),
    dates: [daysBefore(created, 14), created],
  };
}

/** The types of files in the archive, for the numbers on the dashboard (#493). */

/** So many types have a line of their own. */
const most = 5;

/**
 * The names that people know, in the order of the technical names. They are the same in all languages. Any other type
 * has its technical name.
 */
const names: Readonly<Record<string, string>> = {
  'application/msword': 'DOC',
  'application/pdf': 'PDF',
  'application/vnd.ms-excel': 'XLS',
  'application/vnd.ms-powerpoint': 'PPT',
  'application/vnd.oasis.opendocument.presentation': 'ODP',
  'application/vnd.oasis.opendocument.spreadsheet': 'ODS',
  'application/vnd.oasis.opendocument.text': 'ODT',
  'application/vnd.openxmlformats-officedocument.presentationml.presentation': 'PPTX',
  'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet': 'XLSX',
  'application/vnd.openxmlformats-officedocument.wordprocessingml.document': 'DOCX',
  'image/gif': 'GIF',
  'image/heic': 'HEIC',
  'image/jpeg': 'JPEG',
  'image/png': 'PNG',
  'image/tiff': 'TIFF',
  'image/webp': 'WebP',
  'message/rfc822': 'EML',
  'text/csv': 'CSV',
  'text/html': 'HTML',
  'text/plain': 'TXT',
};

export const typeName = (type: string): string => names[type] ?? type;

export interface Share {
  /** Missing for the rest of the types together. */
  type?: string;
  count: number;
  /** From 0 to 1. */
  part: number;
}

interface TypeCount {
  mime_type: string;
  mime_type_count: number;
}

/** The largest types and the rest. With only one type, there is nothing to compare. */
export function sharesOf(counts: readonly TypeCount[]): Share[] {
  const all = counts.reduce((sum, { mime_type_count }) => sum + mime_type_count, 0);
  if (counts.length < 2 || !all) return [];
  const sorted = counts.toSorted((one, other) => other.mime_type_count - one.mime_type_count);
  const shares: Share[] = sorted
    .slice(0, most)
    .map(({ mime_type: type, mime_type_count: count }) => ({ type, count, part: count / all }));
  const rest = sorted.slice(most).reduce((sum, { mime_type_count }) => sum + mime_type_count, 0);
  return rest ? [...shares, { count: rest, part: rest / all }] : shares;
}

import type { Document } from '../../api/client.ts';

/** What the server adds to a document that a search in the words has found (#49). */
export interface SearchHit {
  score?: number | null;
  /** HTML with only `<b>` in it. Everything else is escaped. */
  highlights?: string;
  note_highlights?: string;
}

export const hitOf = (document: Document): SearchHit | undefined =>
  (document as { __search_hit__?: SearchHit }).__search_hit__;

/** The words of the server when a search can miss documents, for example while it builds its index (#49). */
export const warningOf = (list: object | undefined): string | undefined =>
  (list as { search_warning?: string | null } | undefined)?.search_warning || undefined;

export interface Part {
  text: string;
  isMarked: boolean;
}

const entities: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };

const readEntities = (text: string) =>
  text.replace(/&(?:#(\d+)|#x([\da-f]+)|(\w+));/gi, (whole, decimal, hex, name) => {
    if (name) return entities[name.toLowerCase()] ?? whole;
    const code = decimal ? Number(decimal) : Number.parseInt(hex, 16);
    return code <= 0x10ffff ? String.fromCodePoint(code) : whole;
  });

/**
 * Takes a found passage apart. The words come from a stored file, so they
 * never get into the page as HTML, whatever the server sends.
 */
export function readPassage(html: string): Part[] {
  let isMarked = false;
  return html.split(/(<\/?b>)/i).flatMap((piece) => {
    if (/^<\/?b>$/i.test(piece)) {
      isMarked = piece[1] !== '/';
      return [];
    }
    return piece ? [{ text: readEntities(piece), isMarked }] : [];
  });
}

/** The three levels of the bar. */
export const relevance = (score: number): 'low' | 'medium' | 'high' => {
  if (score < 0.3) return 'low';
  return score < 0.7 ? 'medium' : 'high';
};

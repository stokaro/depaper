import type { Document } from '../api/client.ts';

/**
 * The version whose text the page shows. The server lists the newest one first. It can have a smaller ID than
 * an older one, when two of them were uploaded at the same time.
 */
export const shownVersion = ({
  id,
  versions,
  displayedVersion,
}: Pick<Document, 'id' | 'versions'> & { displayedVersion?: number }): number =>
  displayedVersion ?? versions[0]?.id ?? id;

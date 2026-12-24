import type { Name } from '../api/client.ts';
import type { Translate } from '../text/catalog.ts';
import type { TagChange } from './tag-changes.ts';

type Names = ReadonlyMap<number, Name> | null | undefined;

/** The names of these tags. The ones that the user may not see are only counted. */
export function tagNames(ids: readonly number[], tags: Names, text: Translate): string {
  const names = ids.flatMap((id) => tags?.get(id)?.name ?? []);
  const count = ids.length - names.length;
  return [...names, ...(count ? [text('private-tags', { count })] : [])].join(', ');
}

/** Says for each change what the server did, and why. */
export const tagWords = (changes: readonly TagChange[], known: Names, text: Translate): string[] =>
  changes.map(({ way, reason, tags: ids, others: reasons }) => {
    const tags = tagNames(ids, known, text);
    const others = tagNames(reasons, known, text);
    if (way === 'removed') {
      if (reason === 'above') return text('tags-removed-with', { tags, others });
      return text(reason === 'inbox' ? 'tags-removed-inbox' : 'tags-removed', { tags });
    }
    if (way === 'added')
      return reason ? text('tags-added-with', { tags, others }) : text('tags-added', { tags });
    if (reason === 'hidden') return text('tags-stay-hidden', { tags, count: ids.length });
    return reason ? text('tags-stay-for', { tags, others }) : text('tags-stay', { tags });
  });

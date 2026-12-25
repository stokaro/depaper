import { type ReactNode, useMemo } from 'react';
import type { Tag } from '../api/client.ts';
import styles from './fields.module.css';
import { tagPath } from './tag-tree.ts';

/**
 * How a field with tags shows its list, and what its search looks at. A tag has its color and the names of the
 * ones above it, and the search finds it by these too.
 */
export function useTagOptions(items: readonly Tag[] | undefined): {
  tags: ReadonlyMap<number, Tag>;
  fullName: (tag: Tag) => string;
  option: (tag: Tag) => ReactNode;
} {
  return useMemo(() => {
    const tags = new Map(items?.map((tag) => [tag.id, tag]));
    const above = (tag: Tag) =>
      tagPath(tag, tags)
        .slice(0, -1)
        .map(({ name }) => `${name} › `)
        .join('');
    return {
      tags,
      fullName: (tag) => above(tag) + tag.name,
      option: (tag) => (
        <>
          <span className={styles.swatch} style={{ backgroundColor: tag.color }} />
          <span dir="auto">
            {above(tag) && <span className={styles.above}>{above(tag)}</span>}
            {tag.name}
          </span>
        </>
      ),
    };
  }, [items]);
}

import type { Tag } from '../api/client.ts';
import { useLanguage } from '../text/language.tsx';
import styles from './tag-label.module.css';

export const TagLabel = ({ tag }: { tag: Tag }) => (
  <span className={styles.label} style={{ backgroundColor: tag.color, color: tag.text_color }}>
    {tag.name}
  </span>
);

/** Shows the first tags of a document in one line, and how many more there are. */
export function TagLabels({ ids, tags, limit }: { ids: number[]; tags: Map<number, Tag>; limit: number }) {
  const { text } = useLanguage();
  const known = ids.flatMap((id) => tags.get(id) ?? []);
  return (
    <span className={styles.labels}>
      {known.slice(0, limit).map((tag) => (
        <TagLabel key={tag.id} tag={tag} />
      ))}
      {known.length > limit && (
        <span className={styles.more}>{text('more-tags', { more: known.length - limit })}</span>
      )}
    </span>
  );
}

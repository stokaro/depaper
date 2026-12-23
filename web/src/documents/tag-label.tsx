import type { Tag } from '../api/client.ts';
import styles from './tag-label.module.css';

/** `name` can have the names of the tags above in front. */
export const TagLabel = ({
  tag,
  name = tag.name,
}: {
  tag: Pick<Tag, 'name' | 'color' | 'text_color'>;
  name?: string;
}) => (
  <span className={styles.label} dir="auto" style={{ backgroundColor: tag.color, color: tag.text_color }}>
    {name}
  </span>
);

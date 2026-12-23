import type { Tag } from '../api/client.ts';
import { tagColors } from '../preferences/theme.ts';
import styles from './tag-label.module.css';

/** `name` can have the names of the tags above in front. */
export const TagLabel = ({ tag, name = tag.name }: { tag: Pick<Tag, 'name' | 'color'>; name?: string }) => (
  <span className={styles.label} dir="auto" style={tagColors(tag.color)}>
    {name}
  </span>
);

import { useMemo } from 'react';
import type { Tag } from '../api/client.ts';
import { tagColors } from '../preferences/theme.ts';
import { useLanguage } from '../text/language.tsx';
import type { ChoiceProps } from './choice-fields.tsx';
import styles from './fields.module.css';
import { ManyField } from './many-field.tsx';
import { tagPath, withoutTag, withTag } from './tag-tree.ts';

/**
 * Picks tags in their colors. The search also finds a tag by the names above it. A tag comes with the ones
 * above it, and takes everything below it away.
 */
export function TagsField(props: ChoiceProps<number[], Tag>) {
  const { items } = props;
  const { text } = useLanguage();
  const tags = useMemo(() => new Map(items?.map((tag) => [tag.id, tag])), [items]);
  const [fullName, option] = useMemo(() => {
    const above = (tag: Tag) => tagPath(tag, tags).slice(0, -1);
    const path = (tag: Tag) =>
      above(tag)
        .map(({ name }) => `${name} › `)
        .join('');
    return [
      (tag: Tag) => path(tag) + tag.name,
      (tag: Tag) => (
        <>
          <span className={styles.swatch} style={{ backgroundColor: tag.color }} />
          <span dir="auto">
            {path(tag) && <span className={styles.above}>{path(tag)}</span>}
            {tag.name}
          </span>
        </>
      ),
    ];
  }, [tags]);
  return (
    <ManyField<Tag>
      {...props}
      hidden={(count) => text('private-tags', { count })}
      empty={text('no-tags')}
      fullName={fullName}
      option={option}
      colors={(tag) => tagColors(tag.color)}
      add={(chosen, id) => withTag(chosen, id, tags)}
      remove={(chosen, id) => withoutTag(chosen, id, tags)}
    />
  );
}

import type { Tag } from '../api/client.ts';
import { tagColors } from '../preferences/theme.ts';
import { useLanguage } from '../text/language.tsx';
import type { ChoiceProps } from './choice-fields.tsx';
import { ManyField } from './many-field.tsx';
import { useTagOptions } from './tag-options.tsx';
import { withoutTag, withTag } from './tag-tree.ts';

/**
 * Picks tags in their colors. The search also finds a tag by the names above it. A tag comes with the ones
 * above it, and takes everything below it away.
 */
export function TagsField(props: ChoiceProps<number[], Tag>) {
  const { text } = useLanguage();
  const { tags, fullName, option } = useTagOptions(props.items);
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

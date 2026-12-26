import { type OneOfField, readOneOf, readTags, writeOneOf, writeTags } from '../documents/filters/choices.ts';
import { type Filters, withFilters } from '../documents/list-address.ts';
import type { Names } from '../documents/names.ts';
import { ActionButton } from '../parts/button.tsx';
import { Message } from '../parts/message.tsx';
import { useLanguage } from '../text/language.tsx';
import type { ListPlace } from './use-place.ts';

const kinds = {
  tag: { words: 'view-gone-tag', filter: 'title-tags' },
  correspondent: { words: 'view-gone-correspondent', filter: 'column-correspondent' },
  document_type: { words: 'view-gone-type', filter: 'field-type' },
  storage_path: { words: 'view-gone-path', filter: 'column-path' },
} as const;

/**
 * A filter can name something that was deleted, or that this user may not see. The page cannot tell the two apart,
 * and nothing goes away before the user says so.
 */
export function GoneEntries({
  place: { setAddress },
  filters,
  names,
}: {
  place: ListPlace;
  filters: Filters;
  names: Names;
}) {
  const { text } = useLanguage();
  const goneIn = (kind: keyof typeof kinds, ids: readonly number[]) => {
    const known = names[kind];
    return known ? ids.filter((id) => !known.has(id)) : [];
  };
  const { choice: tags, names: ownTags } = readTags(filters);
  const goneTags = goneIn('tag', [...tags.chosen, ...tags.excluded]);
  const isLeft = (gone: readonly number[]) => (id: number) => !gone.includes(id);
  const found = [
    {
      kind: 'tag' as const,
      gone: goneTags,
      remove: () =>
        withoutGone(
          ownTags,
          writeTags({
            ...tags,
            chosen: tags.chosen.filter(isLeft(goneTags)),
            excluded: tags.excluded.filter(isLeft(goneTags)),
          }),
        ),
    },
    ...(['correspondent', 'document_type', 'storage_path'] satisfies OneOfField[]).map((kind) => {
      const { choice, names: own } = readOneOf(filters, kind);
      const gone = goneIn(kind, choice.ids);
      return {
        kind,
        gone,
        remove: () => withoutGone(own, writeOneOf(kind, { ...choice, ids: choice.ids.filter(isLeft(gone)) })),
      };
    }),
  ];
  const withoutGone = (own: string[], left: Filters) =>
    setAddress((current) => withFilters(current, own, left));
  return found
    .filter(({ gone }) => gone.length > 0)
    .map(({ kind, gone, remove }) => (
      <Message
        key={kind}
        kind="info"
        actions={
          <ActionButton
            aria-label={text('view-remove-gone-of', { count: gone.length, name: text(kinds[kind].filter) })}
            onPress={remove}
          >
            {text('view-remove-gone', { count: gone.length })}
          </ActionButton>
        }
      >
        {text(kinds[kind].words, { count: gone.length })}
      </Message>
    ));
}

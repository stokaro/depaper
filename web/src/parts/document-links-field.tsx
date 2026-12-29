import { useQuery } from '@tanstack/react-query';
import { useMemo } from 'react';
import { useHref } from 'react-router';
import { titlesQuery } from '../api/queries.ts';
import { useLanguage } from '../text/language.tsx';
import type { Choice, ChoiceProps } from './choice-fields.tsx';
import { ManyField } from './many-field.tsx';
import { useTitleSearch } from './title-search.tsx';

/**
 * Links to other documents, found by their titles. A link appears in both documents, so only those are
 * offered that the user may change. A filter can also look for read-only documents.
 */
export function DocumentLinksField({
  without,
  needsChange = true,
  ...props
}: Omit<ChoiceProps<number[], Choice>, 'items'> & {
  /** The document that has the field. It cannot link to itself. */
  without?: number | undefined;
  needsChange?: boolean;
}) {
  const { value, typed } = props;
  const { text } = useLanguage();
  const { items, found, ...search } = useTitleSearch(typed, { without, needsChange });
  const titles = useQuery(titlesQuery(value));
  const documents = useHref('/documents');

  const known = useMemo(() => {
    // The title of a new link is in the results, before the server is asked for it.
    const names = new Map(titles.data);
    for (const { id, title } of found) if (value.includes(id)) names.set(id, title);
    const isComplete = !value.length || (!titles.isPending && !titles.isPlaceholderData);
    if (!isComplete && value.some((id) => !names.has(id))) return undefined;
    return new Map(
      [...names].map(([id, title]) => [id, { id, name: title || text('untitled', { id: String(id) }) }]),
    );
  }, [titles.data, titles.isPending, titles.isPlaceholderData, found, value, text]);
  return (
    <ManyField<Choice>
      {...props}
      items={items}
      known={known}
      hidden={(count) => text('unavailable-documents', { count })}
      empty={text('no-links')}
      address={({ id }) => `${documents}/${id}/details`}
      search={search}
    />
  );
}

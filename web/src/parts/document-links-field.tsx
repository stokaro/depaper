import { useQuery } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import { useHref } from 'react-router';
import { titleSearchQuery, titlesQuery } from '../api/queries.ts';
import { useLanguage } from '../text/language.tsx';
import type { ChoiceProps } from './choice-fields.tsx';
import styles from './fields.module.css';
import { ManyField } from './many-field.tsx';

interface Linked {
  id: number;
  name: string;
}

/** The search of the server begins here. */
const leastLetters = 2;

/** The text of a field, a moment after the user has stopped typing. */
function useCalm(text: string): string {
  const [calm, setCalm] = useState(text);
  useEffect(() => {
    const timer = setTimeout(() => setCalm(text), 250);
    return () => clearTimeout(timer);
  }, [text]);
  return calm;
}

/**
 * Links to other documents, found by their titles. A link appears in both documents, so only those are
 * offered that the user may change. A linked document that the user may not see stays.
 */
export function DocumentLinksField({
  without,
  ...props
}: Omit<ChoiceProps<number[], Linked>, 'items'> & {
  /** The document that has the field. It cannot link to itself. */
  without?: number | undefined;
}) {
  const { value, typed } = props;
  const { text } = useLanguage();
  const wanted = typed?.text.trim() ?? '';
  const words = useCalm(wanted);
  const search = useQuery({ ...titleSearchQuery(words), enabled: words.length >= leastLetters });
  const titles = useQuery(titlesQuery(value));
  const documents = useHref('/documents');

  const isLong = wanted.length >= leastLetters;
  const isOld = isLong && (words !== wanted || search.isPending || search.isPlaceholderData);
  const found = search.data;
  const results = useMemo(
    () => (isLong ? found?.results.filter(({ id }) => id !== without) : []),
    [found, isLong, without],
  );
  // React Aria reads the entries again for each new list.
  const items = useMemo(
    () =>
      results
        ?.filter(({ user_can_change }) => user_can_change !== false)
        .map(({ id, title }) => ({ id, name: title || text('untitled', { id: String(id) }) })),
    [results, text],
  );
  const known = useMemo(() => {
    // The title of a new link is in the results, before the server is asked for it.
    const names = new Map(titles.data);
    for (const { id, title } of found?.results ?? []) if (value.includes(id)) names.set(id, title);
    const isComplete = !value.length || (!titles.isPending && !titles.isPlaceholderData);
    if (!isComplete && value.some((id) => !names.has(id))) return undefined;
    return new Map(
      [...names].map(([id, title]) => [id, { id, name: title || text('untitled', { id: String(id) }) }]),
    );
  }, [titles.data, titles.isPending, titles.isPlaceholderData, found, value, text]);

  const nothing = () => {
    if (!isLong) return text('links-type', { count: leastLetters });
    if (search.isError) return text('links-failed');
    return isOld ? text('loading') : text('no-match');
  };
  const leftOut = (results?.length ?? 0) - (items?.length ?? 0);
  const more = isLong && (found?.next ?? null) !== null;
  return (
    <ManyField<Linked>
      {...props}
      items={items}
      known={known}
      hidden={(count) => text('unavailable-documents', { count })}
      empty={text('no-links')}
      address={({ id }) => `${documents}/${id}/details`}
      search={{
        isOld,
        nothing: nothing(),
        below: !isOld && (leftOut > 0 || more) && (
          <p role="status" className={styles.belowList}>
            {leftOut > 0 && <span>{text('links-left-out', { count: leftOut })} </span>}
            {more && <span>{text('links-more')}</span>}
          </p>
        ),
      }}
    />
  );
}

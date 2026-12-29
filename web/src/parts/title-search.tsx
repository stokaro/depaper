import { useQuery } from '@tanstack/react-query';
import { type ReactNode, useEffect, useMemo, useState } from 'react';
import { titleSearchQuery } from '../api/queries.ts';
import { useLanguage } from '../text/language.tsx';
import type { Choice, Typed } from './choice-fields.tsx';
import styles from './fields.module.css';

/** The search of the server begins here. */
const leastLetters = 2;

/** The text of a field, a moment after the user has stopped typing. */
export function useCalm(text: string): string {
  const [calm, setCalm] = useState(text);
  useEffect(() => {
    const timer = setTimeout(() => setCalm(text), 250);
    return () => clearTimeout(timer);
  }, [text]);
  return calm;
}

export interface TitleSearch {
  /** The documents that the user can choose now. Nothing before the first answer. */
  items: Choice[] | undefined;
  /** The items do not fit to the text yet. */
  isOld: boolean;
  /** Stands in the place of an empty list. */
  nothing: string;
  below: ReactNode;
  /** Everything that the last search has found, also after the user has chosen one of it. */
  found: readonly { id: number; title: string }[];
}

const none: TitleSearch['found'] = [];

/** Finds documents by the text that the user has typed into a field. */
export function useTitleSearch(
  typed: Typed | undefined,
  {
    without,
    needsChange = false,
    withDate = false,
  }: {
    /** This document is not in the list. */
    without?: number | undefined;
    /** Offers only the documents that the user may change. A line below the list has the number of the others. */
    needsChange?: boolean;
    withDate?: boolean;
  } = {},
): TitleSearch {
  const { text } = useLanguage();
  const wanted = typed?.text.trim() ?? '';
  const words = useCalm(wanted);
  const search = useQuery({ ...titleSearchQuery(words, withDate), enabled: words.length >= leastLetters });
  const isLong = wanted.length >= leastLetters;
  const isOld = isLong && (words !== wanted || search.isPending || search.isPlaceholderData);
  const found = search.data;
  // Tab can select an entry before the reply to a new search arrives.
  // In a list of links, selecting the previous match again would remove it.
  const results = useMemo(
    () => (isLong && !isOld ? found?.results.filter(({ id }) => id !== without) : []),
    [found, isLong, isOld, without],
  );
  // React Aria reads the entries again for each new list.
  const items = useMemo(
    () =>
      results
        ?.filter(({ user_can_change }) => !needsChange || user_can_change !== false)
        .map(({ id, title, created }) => ({
          id,
          name:
            (title || text('untitled', { id: String(id) })) + (withDate && created ? ' · ' + created : ''),
        })),
    [results, needsChange, text, withDate],
  );
  const nothing = () => {
    if (!isLong) return text('links-type', { count: leastLetters });
    if (search.isError) return text('links-failed');
    return isOld ? text('loading') : text('no-match');
  };
  const leftOut = (results?.length ?? 0) - (items?.length ?? 0);
  const more = isLong && (found?.next ?? null) !== null;
  return {
    items,
    isOld,
    nothing: nothing(),
    below: !isOld && (leftOut > 0 || more) && (
      <p role="status" className={styles.belowList}>
        {leftOut > 0 && <span>{text('links-left-out', { count: leftOut })} </span>}
        {more && <span>{text('links-more')}</span>}
      </p>
    ),
    found: found?.results ?? none,
  };
}

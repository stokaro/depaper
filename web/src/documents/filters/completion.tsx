import { useQuery } from '@tanstack/react-query';
import { type KeyboardEvent, useEffect, useId, useState } from 'react';
import { api, body } from '../../api/client.ts';
import { answerLimit } from '../../api/server-state.ts';
import { useLanguage } from '../../text/language.tsx';
import styles from './text-filter.module.css';

/** Complete the word at the end of the entry, without applying the document filter. */
export function useCompletion(value: string, isQuery: boolean, onPick: (value: string) => void) {
  const { text } = useLanguage();
  const id = useId();
  const [focused, setFocused] = useState(false);
  const [dismissed, setDismissed] = useState<string>();
  const [active, setActive] = useState<number>();
  const [settled, setSettled] = useState('');
  const term = value.match(/[\p{L}\p{M}\p{N}]+$/u)?.[0] ?? '';
  const shouldAsk = focused && isQuery && dismissed !== value && [...term].length >= 2;
  useEffect(() => {
    if (!shouldAsk) return;
    const timer = setTimeout(() => setSettled(term), 500);
    return () => clearTimeout(timer);
  }, [term, shouldAsk]);
  const { data } = useQuery({
    queryKey: ['word-suggestions', settled],
    enabled: shouldAsk && settled === term,
    gcTime: 0,
    retry: false,
    queryFn: async ({ signal }) =>
      body(
        await api.GET('/api/search/autocomplete/', {
          params: { query: { term: settled } },
          signal: AbortSignal.any([signal, answerLimit()]),
        }),
      ),
  });
  const results = shouldAsk && settled === term ? (data?.filter((word) => word !== term) ?? []) : [];
  const word = active === undefined ? undefined : results[active];
  const open = results.length > 0;
  const close = () => {
    setDismissed(value);
    setActive(undefined);
  };
  const reset = () => {
    setDismissed(undefined);
    setActive(undefined);
  };
  const pick = (word: string) => {
    const completed = `${value.slice(0, -term.length)}${word}`;
    setDismissed(completed);
    setActive(undefined);
    onPick(completed);
  };
  const onKey = (event: KeyboardEvent) => {
    if (!open || event.nativeEvent.isComposing) return false;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      const next = event.key === 'ArrowDown' ? (active ?? -1) + 1 : (active ?? results.length) - 1;
      setActive(next < 0 || next >= results.length ? undefined : next);
    } else if (event.key === 'Enter' && word) pick(word);
    else if (event.key === 'Escape') close();
    else return false;
    event.preventDefault();
    event.stopPropagation();
    return true;
  };
  return {
    field: {
      onFocus: () => {
        setFocused(true);
        reset();
      },
      onBlur: () => {
        setFocused(false);
        setActive(undefined);
      },
    },
    input: isQuery
      ? {
          role: 'combobox',
          'aria-autocomplete': 'list' as const,
          'aria-expanded': open,
          'aria-controls': open ? id : undefined,
          'aria-activedescendant': word ? `${id}-${active}` : undefined,
        }
      : {},
    close,
    reset,
    onKey,
    popup: open && (
      <>
        <span className={styles.unseen} role="status">
          {text('search-completion-count', { count: results.length })}
        </span>
        <div id={id} role="listbox" aria-label={text('search-completions')} className={styles.completion}>
          {results.map((word, index) => (
            <button
              key={word}
              type="button"
              role="option"
              tabIndex={-1}
              id={`${id}-${index}`}
              aria-selected={active === index}
              dir="auto"
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => pick(word)}
            >
              {word}
            </button>
          ))}
        </div>
      </>
    ),
  };
}

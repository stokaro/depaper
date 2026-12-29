import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { api, body, type Document, type Suggestions } from '../api/client.ts';
import { usePreference } from '../start/app.tsx';
import type { Names } from './names.ts';
import { shownVersion } from './shown-version.ts';
import type { Replaced } from './suggestions.ts';

export interface SuggestionsState {
  canAsk: boolean;
  /** Undefined until the server has answered once. */
  answer: Suggestions | undefined;
  isAsking: boolean;
  hasFailed: boolean;
  /** Asks, or asks again. */
  ask: () => void;
  /** What an offer has taken out of its field. */
  replaced: Replaced;
  /** Keeps the value of a field that makes room for an offer now. */
  keep: (before: Replaced) => void;
}

/**
 * What the server suggests for the fields. It asks by itself for a document from the inbox, and otherwise after a
 * click. The answer is only for this text of this document. Nobody asks again without a click as long as the
 * document stays open with the same text, because the offers would change below the pointer.
 */
export function useSuggestions(document: Document, tags: Names['tag'], mayChange: boolean): SuggestionsState {
  const { id, content } = document;
  const asksItself = usePreference('document_editing.auto_suggest');
  const isInInbox = document.tags.some((tag) => tags?.get(tag)?.is_inbox_tag);
  // A save can take the document out of the inbox. The offers stay.
  const [isWanted, setWanted] = useState(false);
  if (!isWanted && asksItself && isInInbox) setWanted(true);
  const [text, setText] = useState({ content, round: 0 });
  if (text.content !== content) setText({ content, round: text.round + 1 });

  const [replaced, setReplaced] = useState<Replaced>({});
  const { data, isFetching, isError, refetch } = useQuery({
    // Not below the key of the document: a save loads everything there again.
    queryKey: ['suggestions', id, shownVersion(document), text.round],
    queryFn: async ({ signal }) =>
      body(await api.GET('/api/documents/{id}/suggestions/', { params: { path: { id } }, signal })),
    enabled: isWanted && mayChange,
    staleTime: Number.POSITIVE_INFINITY,
    // The next visit asks again: rules and other documents can have changed meanwhile.
    gcTime: 0,
    refetchOnWindowFocus: false,
  });
  return {
    canAsk: mayChange,
    answer: mayChange ? data : undefined,
    isAsking: isFetching,
    hasFailed: isError && !isFetching,
    ask: () => {
      if (!mayChange) return;
      if (!isWanted) setWanted(true);
      else if (!isFetching) refetch();
    },
    replaced,
    keep: (before) => setReplaced((others) => ({ ...others, ...before })),
  };
}

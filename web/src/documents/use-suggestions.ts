import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { api, body, type Document, type ModelSuggestions, type Suggestions } from '../api/client.ts';
import { askModel } from '../api/model.ts';
import type { PreferenceValue } from '../preferences/table.ts';
import { useMyself, usePreference } from '../start/app.tsx';
import type { Names } from './names.ts';
import { shownVersion } from './shown-version.ts';
import { joined, type Replaced } from './suggestions.ts';

export type Source = PreferenceValue<'document_editing.suggestion_source'>;

export interface SuggestionsState {
  canAsk: boolean;
  /** Undefined until the server has answered once. */
  answer: Suggestions | undefined;
  model: ModelSuggestions | undefined;
  source: Source;
  preferred: Source;
  canChoose: boolean;
  choose: (next: Source) => void;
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
  const canChoose = useMyself().settings.ai_enabled === true && mayChange;
  const preferred = usePreference('document_editing.suggestion_source');
  const [picked, choose] = useState<Source>();
  const source = canChoose ? (picked ?? preferred) : 'ml';
  const isInInbox = document.tags.some((tag) => tags?.get(tag)?.is_inbox_tag);
  // A save can take the document out of the inbox. The offers stay.
  const [isWanted, setWanted] = useState(false);
  if (!isWanted && asksItself && isInInbox) setWanted(true);
  const version = shownVersion(document);
  const [text, setText] = useState({ content, version, round: 0 });
  if (text.content !== content || text.version !== version) {
    setText({ content, version, round: text.round + 1 });
    // A manual request covers only the text the editor chose to send.
    if (canChoose) setWanted(asksItself && isInInbox);
  }

  const [replaced, setReplaced] = useState<Replaced>({});
  const useLocal = mayChange && source !== 'ai';
  const useModel = canChoose && source !== 'ml';
  const local = useQuery({
    // Not below the key of the document: a save loads everything there again.
    queryKey: ['suggestions', id, version, text.round],
    queryFn: async ({ signal }) =>
      body(await api.GET('/api/documents/{id}/suggestions/', { params: { path: { id } }, signal })),
    enabled: isWanted && useLocal,
    staleTime: Number.POSITIVE_INFINITY,
    // The next visit asks again: rules and other documents can have changed meanwhile.
    gcTime: 0,
    refetchOnWindowFocus: false,
  });
  // Only an inbox preference can start a model request by itself. After
  // the first answer or failure, even a page-wide recovery must leave it
  // alone. Manual requests use refetch on this particular text and version.
  const remote = useQuery({
    queryKey: ['model-suggestions', id, version, text.round],
    queryFn: ({ signal }) => askModel(id, signal),
    enabled: ({ state }) => useModel && asksItself && isInInbox && state.status === 'pending',
    retry: false,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
  const model = useModel && !remote.isError ? remote.data : undefined;
  const isAsking = (useLocal && local.isFetching) || (useModel && remote.isFetching);
  return {
    canAsk: mayChange,
    canChoose,
    source,
    preferred,
    choose,
    model,
    answer: joined(useLocal && !local.isError ? local.data : undefined, model),
    isAsking,
    hasFailed: ((useLocal && local.isError) || (useModel && remote.isError)) && !isAsking,
    ask: () => {
      if (!mayChange || isAsking) return;
      if (!isWanted) setWanted(true);
      else if (useLocal) local.refetch();
      if (useModel) remote.refetch();
    },
    replaced,
    keep: (before) => setReplaced((others) => ({ ...others, ...before })),
  };
}

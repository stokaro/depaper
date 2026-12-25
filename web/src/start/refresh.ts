import type { QueryClient } from '@tanstack/react-query';
import type { Document } from '../api/client.ts';
import type { LiveMessage } from '../api/live.ts';
import { documentQuery, trash } from '../api/queries.ts';
import type { Live } from './live.ts';

/** Milliseconds. The messages about one change come together. */
const pauseOfMessages = 200;
/** Milliseconds between two times that a list loads again. Another user can import a thousand files. */
const pauseOfLists = 5000;

/** Loads what begins with this key, once for all messages that come together. A list can be large. */
function loader(queries: QueryClient, key: string) {
  let loaded = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const load = () => {
    clearTimeout(timer);
    timer = undefined;
    loaded = Date.now();
    queries.invalidateQueries({ queryKey: [key] });
  };
  return {
    now: load,
    soon: () => {
      if (timer !== undefined) return;
      timer = setTimeout(load, Math.max(pauseOfMessages, loaded + pauseOfLists - Date.now()));
    },
  };
}

/** The document in this message, if it is about a change. */
function changedDocument({ type, data }: LiveMessage): { id: number; modified: number } | undefined {
  if (type !== 'document_updated' || typeof data !== 'object' || data === null) return undefined;
  const { document_id, modified } = data as Record<string, unknown>;
  return { id: Number(document_id), modified: Date.parse(String(modified)) };
}

/** Keeps the lists and an open document up to date. The result loads the lists for another reason. */
export function startRefresh(queries: QueryClient, live: Live): { lists: () => void } {
  const lists = loader(queries, 'documents');
  const trashed = loader(queries, trash);
  let wasOpen = false;
  live.listen({
    onMessage: (message) => {
      const { type } = message;
      if (type === 'bulk_operation_status') {
        // The user waits for the new values.
        lists.now();
        queries.invalidateQueries({ queryKey: ['document'] });
      }
      if (type !== 'documents_deleted' && type !== 'document_updated') return;
      lists.soon();
      trashed.soon();
      const changed = changedDocument(message);
      if (!changed) return;
      const { queryKey } = documentQuery(changed.id);
      const known = queries.getQueryData<Document>(queryKey);
      // The page that has saved the change has the answer already.
      if (known && Date.parse(known.modified) !== changed.modified) queries.invalidateQueries({ queryKey });
    },
    onChange: (isOpen) => {
      if (isOpen && wasOpen) {
        lists.soon();
        trashed.soon();
        queries.invalidateQueries({ queryKey: ['document'] });
      }
      wasOpen ||= isOpen;
    },
  });
  return { lists: lists.soon };
}

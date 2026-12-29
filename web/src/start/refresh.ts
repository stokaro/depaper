import type { QueryClient } from '@tanstack/react-query';
import type { Document } from '../api/client.ts';
import type { LiveMessage } from '../api/live.ts';
import { dashboard, documentQuery, statistics, tasks, trash } from '../api/start-queries.ts';
import { openDocuments } from '../documents/open/kept.ts';
import { afterSave } from '../documents/open/updates.ts';
import { progressFrom } from '../uploads/progress.ts';
import { numbersChanged, untilNumbers, viewNumbers } from '../views/use-numbers.ts';
import type { Live } from './live.ts';
import { loader, seldom } from './loader.ts';

/** The document in this message, if it is about a change. */
function changedDocument({ type, data }: LiveMessage): { id: number; modified: number } | undefined {
  if (type !== 'document_updated' || typeof data !== 'object' || data === null) return undefined;
  const { document_id, modified } = data as Record<string, unknown>;
  return { id: Number(document_id), modified: Date.parse(String(modified)) };
}

/** Keeps the lists and an open document up to date. The result loads the lists for another reason. */
export function startRefresh(queries: QueryClient, live: Live): { lists: () => void } {
  const lists = loader(queries, 'documents');
  // Eight lists at once, on a page that stays open all day. So they come as seldom as the numbers.
  const blocks = loader(queries, dashboard, undefined, seldom);
  const numbersOfAll = loader(queries, statistics, undefined, seldom);
  const loadDashboard = () => {
    blocks.soon();
    numbersOfAll.soon();
  };
  const trashed = loader(queries, trash);
  const numbers = loader(queries, viewNumbers, untilNumbers);
  const taskCounts = loader(queries, tasks);
  const countAgain = () => {
    numbersChanged();
    numbers.soon();
  };
  let wasOpen = false;
  live.listen({
    onMessage: (message) => {
      const { type } = message;
      if (type === 'bulk_operation_status') {
        // The user waits for the new values.
        lists.now();
        loadDashboard();
        countAgain();
        queries.invalidateQueries({ queryKey: ['document'] });
      }
      const step = progressFrom(message);
      // No other message says something about a task.
      if (type === 'bulk_operation_status' || step?.progress.isEnd) taskCounts.soon();
      if (step?.hasDocument) {
        lists.soon();
        loadDashboard();
        countAgain();
      }
      if (type !== 'documents_deleted' && type !== 'document_updated') return;
      lists.soon();
      loadDashboard();
      trashed.soon();
      countAgain();
      if (type === 'documents_deleted') {
        const { documents } = (message.data ?? {}) as { documents?: unknown };
        if (Array.isArray(documents)) {
          for (const id of documents) {
            if (typeof id === 'number') queries.invalidateQueries({ queryKey: documentQuery(id).queryKey });
          }
        }
        return;
      }
      const changed = changedDocument(message);
      if (!changed) return;
      const current = () => {
        const version = openDocuments().find(({ id }) => id === changed.id)?.entries?.textVersion;
        return documentQuery(changed.id, version);
      };
      const check = () => {
        const known = queries.getQueryData<Document>(current().queryKey);
        if (known && Date.parse(known.modified) !== changed.modified)
          void queries.invalidateQueries({ queryKey: documentQuery(changed.id).queryKey });
      };
      afterSave(changed.id, () => {
        // A save can have released the editor's version since the message arrived.
        const query = current();
        // Join an unfinished read. An invalidation on its own can be lost when that read completes.
        if (queries.getQueryState(query.queryKey)?.fetchStatus === 'fetching')
          void queries.fetchQuery({ ...query, staleTime: 0 }).then(
            () => afterSave(changed.id, check),
            () => {},
          );
        else check();
      });
    },
    onChange: (isOpen) => {
      if (isOpen && wasOpen) {
        lists.soon();
        loadDashboard();
        trashed.soon();
        countAgain();
        taskCounts.soon();
        queries.invalidateQueries({ queryKey: ['document'] });
      }
      wasOpen ||= isOpen;
    },
  });
  return {
    lists: () => {
      lists.soon();
      loadDashboard();
    },
  };
}

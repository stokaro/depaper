import type { QueryClient } from '@tanstack/react-query';
import { RequestError } from '../api/client.ts';
import { loadTags, tagsQuery } from '../api/queries.ts';
import { answerLimit } from '../api/server-state.ts';

/**
 * A change removes a tag, and the tags did not load. Nobody can say which other ones lie below it and would go
 * away with it. Nothing was sent.
 */
export class TagsUnknown extends Error {}

/** The save would take more tags away than the page has named, because of an inbox tag. Nothing was sent. */
export class MoreTagsGo extends Error {}

/** The tags as they are now. No live message says that somebody has moved one below another. */
export async function newestTags(queries: QueryClient) {
  try {
    const newest = await loadTags(answerLimit());
    // The page can have asked before, and that answer can still be on its way. It is older than this one.
    await queries.cancelQueries({ queryKey: tagsQuery.queryKey });
    queries.setQueryData(tagsQuery.queryKey, newest);
    return newest;
  } catch (error) {
    // The end of the session has its own dialog, and it must know that this change was not saved.
    throw error instanceof RequestError && error.kind === 'signed-out' ? error : new TagsUnknown();
  }
}

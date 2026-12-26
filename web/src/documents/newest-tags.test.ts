import { QueryClient } from '@tanstack/react-query';
import { expect, it, vi } from 'vitest';

/** The answers of the server, in the order of the questions. */
const answers: ((tags: Map<number, object>) => void)[] = [];
const loadTags = () => new Promise((done) => answers.push(done));
vi.mock('../api/client.ts', () => ({ RequestError: class extends Error {} }));
vi.mock('../api/server-state.ts', () => ({ answerLimit: () => undefined }));
vi.mock('../api/queries.ts', () => ({ loadTags, tagsQuery: { queryKey: ['tags'], queryFn: loadTags } }));

const { newestTags } = await import('./newest-tags.ts');

it('an older answer that comes later does not replace the newest tags', async () => {
  const queries = new QueryClient();
  // The page has asked when the user removed a tag, and the answer is slow.
  const older = queries.fetchQuery({ queryKey: ['tags'], queryFn: loadTags }).catch(() => undefined);
  const newest = newestTags(queries);
  const tags = new Map([[5, { parent: 10 }]]);
  answers[1]?.(tags);
  expect(await newest).toBe(tags);
  answers[0]?.(new Map([[5, { parent: null }]]));
  await older;
  expect(queries.getQueryData(['tags'])).toBe(tags);
});

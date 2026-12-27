import { queryOptions } from '@tanstack/react-query';
import { api, body } from '../api/client.ts';
import { answerLimit } from '../api/server-state.ts';
import { joined, type Lines, readAgain } from './lines.ts';

const logs = 'logs';

/** Only the end of a file comes again and again. A whole one can have a megabyte. */
const end = 200;
/** If more lines came at once, the page looks so far back for the ones that it has. */
const farther = 5000;

export const logNamesQuery = queryOptions({
  queryKey: [logs],
  queryFn: async ({ signal }) =>
    body(await api.GET('/api/logs/', { signal: AbortSignal.any([signal, answerLimit()]) })),
});

export const linesQuery = (name: string, limit: number) => {
  const queryKey = [logs, name, limit];
  return queryOptions({
    queryKey,
    queryFn: async ({ signal, client }) => {
      const read = async (count: number) => {
        const params = { path: { id: name }, query: { limit: count } };
        return body(
          await api.GET('/api/logs/{id}/', { params, signal: AbortSignal.any([signal, answerLimit()]) }),
        );
      };
      const before = client.getQueryData<Lines>(queryKey);
      if (!before) return readAgain(before, await read(limit));
      const news = joined(before, await read(end), limit);
      if (news) return news;
      const lines = await read(Math.max(limit, farther));
      return joined(before, lines, limit) ?? readAgain(before, lines.slice(-limit));
    },
    // The lines keep their numbers and are never compared one by one.
    structuralSharing: false,
  });
};

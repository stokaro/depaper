import { api, ask, body, longestSilence } from './client.ts';

/** By default the server allows 120 seconds each for suggestions and translation. */
export async function askModel(id: number, signal: AbortSignal) {
  return body(
    await api.GET('/api/documents/{id}/ai_suggestions/', {
      params: { path: { id } },
      signal,
      fetch: (request) => ask(request, 240_000 + longestSilence),
    }),
  );
}

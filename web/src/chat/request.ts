import { pageAddress } from '../address.ts';
import { changeHeaders } from '../api/client.ts';
import type { components } from '../api/schema.ts';
import { readAnswer } from './read-answer.ts';

export async function askDocuments(
  q: string,
  id: number | undefined,
  signal: AbortSignal,
  append: (part: string) => void,
) {
  const payload: components['schemas']['ChatStreamingRequest'] = id ? { q, document_id: id } : { q };
  const response = await fetch(pageAddress('api/documents/chat/'), {
    method: 'POST',
    signal,
    headers: {
      ...changeHeaders(),
      'Content-Type': 'application/json',
      Accept: 'text/event-stream; version=10',
    },
    body: JSON.stringify(payload),
    redirect: 'error',
  });
  if (
    !response.ok ||
    !response.body ||
    response.headers.get('content-type')?.split(';')[0] !== 'text/event-stream'
  )
    throw Error();
  return readAnswer(response.body, append);
}

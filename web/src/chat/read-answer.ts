// An event stream in name only. The optional JSON suffix belongs to
// the server. Keep partial delimiters out of the visible text.

export interface Source {
  id: number;
  title: string;
}
const divider = '\n\n__PAPERLESS_CHAT_METADATA__';

function sources(text: string): Source[] {
  const value: unknown = JSON.parse(text);
  if (
    !value ||
    typeof value !== 'object' ||
    !('references' in value) ||
    !Array.isArray(value.references) ||
    value.references.length > 5
  )
    throw Error();
  const links: Source[] = [];
  for (const entry of value.references) {
    if (
      !entry ||
      !Number.isSafeInteger(entry.id) ||
      entry.id < 1 ||
      typeof entry.title !== 'string' ||
      links.some(({ id }) => id === entry.id)
    )
      throw Error();
    links.push({ id: entry.id, title: entry.title });
  }
  return links;
}

export async function readAnswer(
  stream: ReadableStream<Uint8Array>,
  append: (part: string) => void,
): Promise<Source[]> {
  const reader = stream.getReader();
  const decoder = new TextDecoder('utf-8', { fatal: true });
  let pending = '';
  let tail: string | undefined;
  let received = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      received += value?.length ?? 0;
      if (received > 6 * 1024 * 1024) throw Error();
      const chunk = decoder.decode(value, { stream: !done });
      if (tail !== undefined) tail += chunk;
      else {
        const text = pending + chunk;
        const at = text.indexOf(divider);
        if (at >= 0) {
          if (at) append(text.slice(0, at));
          tail = text.slice(at + divider.length);
        } else {
          let count = Math.min(text.length, divider.length - 1);
          while (count && !text.endsWith(divider.slice(0, count))) count--;
          if (done) {
            if (count > 2) throw Error();
            count = 0;
          }
          pending = text.slice(text.length - count);
          if (count < text.length) append(text.slice(0, text.length - count));
        }
      }
      if (done) break;
    }
    if (!received) throw Error();
    return tail === undefined ? [] : sources(tail);
  } finally {
    reader.releaseLock();
  }
}

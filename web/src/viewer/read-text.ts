import { fetchFile, type StoredFile } from './file.ts';

/** The beginning of a text, and whether there is more. */
export async function readText(
  file: StoredFile,
  limit: number,
  signal?: AbortSignal,
): Promise<{ content: string; isCut: boolean }> {
  const { body } = await fetchFile(file, signal);
  const decoder = new TextDecoder();
  let content = '';
  let size = 0;
  for (const reader = body?.getReader(); reader; ) {
    const { done, value } = await reader.read();
    if (done) break;
    const rest = value.subarray(0, limit - size);
    content += decoder.decode(rest, { stream: true });
    size += value.length;
    if (size > limit) {
      await reader.cancel();
      return { content, isCut: true };
    }
  }
  return { content: content + decoder.decode(), isCut: false };
}

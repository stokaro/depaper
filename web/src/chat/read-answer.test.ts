import { expect, test } from 'vitest';
import { readAnswer } from './read-answer.ts';

const bytes = new TextEncoder();
const marker = '\n\n__PAPERLESS_CHAT_METADATA__';

test('chat holds back a partial marker without delaying words or breaking a character', async () => {
  const text = 'First\n\nline, říjen 🍋';
  const references = [{ id: 3, title: 'Říjen' }];
  const wire = bytes.encode(text + marker + JSON.stringify({ references }));
  for (let size = 1; size <= wire.length; size++) {
    const parts: string[] = [];
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        for (let at = 0; at < wire.length; at += size) controller.enqueue(wire.slice(at, at + size));
        controller.close();
      },
    });
    expect(await readAnswer(stream, (p) => parts.push(p))).toEqual(references);
    expect(parts.join('')).toBe(text);
  }
});

test('chat never shows an interrupted metadata marker', async () => {
  const parts: string[] = [];
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(bytes.encode('April\n\n__PAPERLESS_CHAT_'));
      controller.close();
    },
  });
  await expect(readAnswer(stream, (part) => parts.push(part))).rejects.toThrow();
  expect(parts.join('')).toBe('April');
});
test('chat accepts plain answers and refuses malformed sources', async () => {
  for (const suffix of ['', `${marker}{`, `${marker}{"references":[{"id":"other","title":"A"}]}`]) {
    const parts: string[] = [];
    const result = readAnswer(
      new ReadableStream<Uint8Array>({
        start(controller) {
          controller.enqueue(bytes.encode(`No.\n${suffix}`));
          controller.close();
        },
      }),
      (p) => parts.push(p),
    );
    if (suffix) await expect(result).rejects.toThrow();
    else expect(await result).toEqual([]);
    expect(parts.join('')).toBe('No.\n');
  }
});

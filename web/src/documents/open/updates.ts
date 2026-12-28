/** The server can announce a save before its reply reaches the browser. Wait for the reply before
 * comparing the time in the message with the time of the document on the page. */
const pending = new Map<number, { count: number; latest?: () => void }>();

export function beginSave(id: number): void {
  const running = pending.get(id);
  if (running) running.count++;
  else pending.set(id, { count: 1 });
}

export function endSave(id: number): void {
  const running = pending.get(id);
  if (!running || --running.count > 0) return;
  pending.delete(id);
  running.latest?.();
}

export function afterSave(id: number, read: () => void): void {
  const running = pending.get(id);
  if (running) running.latest = read;
  else read();
}

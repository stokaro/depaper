import { UNSTABLE_ToastQueue as ToastQueue } from 'react-aria-components';

export interface Notice {
  /** `alarm` needs the attention of the user. */
  kind: 'good' | 'info' | 'alarm';
  text: string;
  /** For example the reason of the server. It is folded at first. */
  details?: string | undefined;
  /** A way to the object that the notice is about, below the base path. */
  link?: { to: string; text: string };
}

export interface KeptNotice extends Notice {
  id: number;
  time: number;
  isSeen: boolean;
}

/** Milliseconds that a popup stays. An error needs more time to read. */
const lifetime = { good: 5000, info: 5000, alarm: 10_000 };

export const popups = new ToastQueue<Notice>({ maxVisibleToasts: 3 });

let kept: readonly KeptNotice[] = [];
let isListOpen = false;
let lastId = 0;
const listeners = new Set<() => void>();

function keep(next: readonly KeptNotice[]): void {
  kept = next;
  for (const listener of listeners) listener();
}

/** The notices behind the bell, the newest first. */
export const keptNotices = (): readonly KeptNotice[] => kept;

export function subscribeToNotices(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * Tells the user something that belongs to no place on the page. A popup goes
 * away by itself. So an alarm also stays in the list, and so does a result that
 * the user can come back to. The returned function takes the popup away before its time.
 */
export function notify(
  notice: Notice,
  {
    isKept = notice.kind === 'alarm',
    hasPopup = true,
    stays = false,
  }: {
    isKept?: boolean;
    hasPopup?: boolean;
    /** The popup has no end of its own. The caller takes it away. */
    stays?: boolean;
  } = {},
): () => void {
  if (isKept) {
    lastId += 1;
    keep([{ ...notice, id: lastId, time: Date.now(), isSeen: isListOpen }, ...kept]);
  }
  // The open list shows the notice already.
  if (!hasPopup || (isKept && isListOpen)) return () => {};
  const key = popups.add(notice, stays ? {} : { timeout: lifetime[notice.kind] });
  return () => popups.close(key);
}

export function showNotices(isOpen: boolean): void {
  isListOpen = isOpen;
  if (isOpen) keep(kept.map((notice) => ({ ...notice, isSeen: true })));
}

/** Without an ID, all of them. */
export function removeNotice(id?: number): void {
  keep(id === undefined ? [] : kept.filter((notice) => notice.id !== id));
}

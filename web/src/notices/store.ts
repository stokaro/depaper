import { UNSTABLE_ToastQueue as ToastQueue } from 'react-aria-components';

export interface Notice {
  /** `alarm` needs the attention of the user. */
  kind: 'good' | 'info' | 'alarm';
  text: string;
  /** For example the reason of the server. It is folded at first. */
  details?: string | undefined;
  /** A way to the object that the notice is about, below the base path. */
  link?: { to: string; text: string };
  /** Takes back what the notice is about. It works once, and the notice goes away with it. */
  undo?: { text: string; run: () => void };
  /** Takes the place of `text`, and changes while the notice is there. */
  live?: LiveText;
}

/** So many times, a screen reader hears how far something is. */
const spokenSteps = 4;

/** A text that says how far something is. */
export class LiveText {
  #text: string;
  #spoken = '';
  #step = 0;
  readonly #listeners = new Set<() => void>();

  constructor(text: string) {
    this.#text = text;
  }

  readonly current = (): string => this.#text;

  /** What a screen reader says. It is empty between the steps, because work can go on for hours. */
  readonly spoken = (): string => this.#spoken;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => this.#listeners.delete(listener);
  };

  /** `share` is how much is done, from 0 to 1. */
  set(text: string, share = 0): void {
    const step = Math.floor(share * spokenSteps);
    // Another notice says the end.
    this.#spoken = step > this.#step && step < spokenSteps ? text : '';
    this.#step = Math.max(step, this.#step);
    this.#text = text;
    for (const listener of this.#listeners) listener();
  }
}

export interface KeptNotice extends Notice {
  id: number;
  time: number;
  isSeen: boolean;
}

/** Milliseconds that a popup stays. An error needs more time to read. */
const lifetime = { good: 5000, info: 5000, alarm: 10_000 };
/** Nobody can read a notice and press its button in less. */
const lifetimeWithUndo = 10_000;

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
 * the user can come back to. The returned function takes the popup away before its time. With `stays`, it takes
 * the notice out of the list too, because the work that it is about is over.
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
  let key: string | undefined;
  let id: number | undefined;
  const closePopup = () => key !== undefined && popups.close(key);
  const leaveList = () => id !== undefined && removeNotice(id);
  const { undo } = notice;
  let undone = false;
  const shown: Notice = undo
    ? {
        ...notice,
        undo: {
          ...undo,
          run: () => {
            if (undone) return;
            undone = true;
            closePopup();
            leaveList();
            undo.run();
          },
        },
      }
    : notice;
  if (isKept) {
    lastId += 1;
    id = lastId;
    keep([{ ...shown, id, time: Date.now(), isSeen: isListOpen }, ...kept]);
  }
  if (hasPopup && !isListOpen)
    key = popups.add(shown, stays ? {} : { timeout: undo ? lifetimeWithUndo : lifetime[notice.kind] });
  return () => {
    closePopup();
    if (stays) leaveList();
  };
}

export function showNotices(isOpen: boolean): void {
  isListOpen = isOpen;
  if (isOpen) {
    popups.clear();
    keep(kept.map((notice) => ({ ...notice, isSeen: true })));
  }
}

/** Without an ID, all of them. */
export function removeNotice(id?: number): void {
  keep(id === undefined ? [] : kept.filter((notice) => notice.id !== id));
}

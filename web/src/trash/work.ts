/** What the user does with the trash at the moment. It goes on while the user opens other pages. */

export type TrashAction = 'restore' | 'empty';

export interface TrashWork {
  action: TrashAction;
  /** What the server has confirmed. */
  done: number;
  total: number;
  submitted?: boolean;
}

/**
 * The IDs in one request. The server also removes so many at once, in one transaction. So after a lost
 * answer, everybody knows about all but these.
 */
export const atOnce = 200;

let work: TrashWork | undefined;
const listeners = new Set<() => void>();

export const currentWork = (): TrashWork | undefined => work;

export function subscribeToWork(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function set(next: TrashWork | undefined): void {
  work = next;
  for (const listener of listeners) listener();
}

/** Begins the work, or returns false while there is another one. The user sees the change of the buttons later. */
export function beginWork(action: TrashAction, total: number): boolean {
  if (work) return false;
  set({ action, done: 0, total });
  return true;
}

/** Sends one request, and returns the IDs that the server has restored or removed. */
export type Send = (action: TrashAction, ids: number[]) => Promise<readonly number[]>;

/**
 * Sends the IDs in portions after `beginWork`, and stops at the first failure. `currentWork()` then still has
 * the number of what is done, until somebody calls `endWork`.
 */
export async function runWork(action: TrashAction, ids: readonly number[], send: Send): Promise<void> {
  for (let start = 0; start < ids.length; start += atOnce) {
    const { length } = await send(action, ids.slice(start, start + atOnce));
    tellWork((work?.done ?? 0) + length);
  }
}

/** Says how much is done. */
export const tellWork = (done: number): void => {
  if (work) set({ ...work, done });
};

/** Once the server accepts a restore, it can finish without this tab. */
export const submittedWork = (): void => {
  if (work?.action === 'restore') set({ ...work, submitted: true });
};

export const hasUnsentWork = (): boolean => work !== undefined && !work.submitted;

export const endWork = (): void => set(undefined);

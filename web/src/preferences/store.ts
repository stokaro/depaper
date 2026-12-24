import { type Json, type PreferenceChanges, withChanges, without } from './table.ts';

export interface PreferenceServer {
  /** Reads the object that is stored now. */
  read: () => Promise<Json>;
  /** Replaces the whole stored object. */
  write: (preferences: Json) => Promise<void>;
}

/** Runs a step when no other tab of this browser is in its own step. */
export type Lock = <Result>(step: () => Promise<Result>) => Promise<Result>;

/** Gets the change that the user has just made in this tab, also if it has the same value as before. */
type Listener = (changes?: PreferenceChanges) => void;

/**
 * The preferences that the interface shows, and the way to save a change.
 *
 * The server knows only the whole object. So each change reads the newest one
 * first and sends it back with nothing but this change in it. A change of
 * another tab stays, and so does everything that Depaper does not know.
 */
export class PreferenceStore {
  private stored: Json;
  /** Changes that the server does not have: they are on their way, failed, or may not be saved. */
  private readonly unsaved = new Map<symbol, PreferenceChanges>();
  /** How many changes this tab has not sent yet. */
  private unsent = 0;
  private shown: Json;
  private readonly canSave: boolean;
  private readonly server: PreferenceServer;
  private readonly lock: Lock;
  private readonly listeners = new Set<Listener>();
  private last: Promise<unknown> = Promise.resolve();

  /**
   * `canSave` is false for a user without the right, and also when the
   * preferences could not be loaded. A write would then replace the stored
   * object with defaults.
   */
  constructor(stored: Json, canSave: boolean, server: PreferenceServer, lock: Lock = (step) => step()) {
    this.stored = stored;
    this.shown = stored;
    this.canSave = canSave;
    this.server = server;
    this.lock = lock;
  }

  /** The object is another one after each change, so React can compare it. */
  readonly current = (): Json => this.shown;

  readonly subscribe = (listener: Listener): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /**
   * Shows the change at once and saves it. The promise fails when the server
   * did not take it. A change that this user may not save lasts until the next
   * reload, and that is no failure.
   */
  async change(changes: PreferenceChanges): Promise<void> {
    // An older value of the same preference may have failed. It must not cover this one.
    for (const [key, older] of this.unsaved) this.unsaved.set(key, without(older, changes));
    const own = Symbol();
    this.unsaved.set(own, changes);
    this.show(changes);
    if (!this.canSave) return;
    this.unsent += 1;
    // One after the other, or the second would read what the first has not written yet.
    const save = this.last.then(() =>
      this.lock(async () => {
        const stored = await this.server.read().finally(() => {
          this.unsent -= 1;
        });
        const next = withChanges(stored, changes);
        await this.server.write(next);
        return next;
      }),
    );
    this.last = save.catch(() => {});
    this.stored = await save;
    this.unsaved.delete(own);
    this.show();
  }

  /** Whether a closed tab would lose a change. A change that is on its way arrives in any case. */
  readonly hasUnsent = (): boolean => this.unsent > 0;

  /** Shows what another tab has saved. */
  async refresh(): Promise<void> {
    await this.last;
    this.stored = await this.server.read();
    this.show();
  }

  private show(changes?: PreferenceChanges): void {
    this.shown = [...this.unsaved.values()].reduce(withChanges, this.stored);
    for (const listener of this.listeners) listener(changes);
  }
}

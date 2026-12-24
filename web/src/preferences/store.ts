import {
  type Json,
  type Preference,
  type PreferenceChanges,
  visibleAtOnce,
  withChanges,
  without,
} from './table.ts';

export interface PreferenceServer {
  /** Reads the object that is stored now. */
  read: () => Promise<Json>;
  /** Replaces the whole stored object. */
  write: (preferences: Json) => Promise<void>;
}

/** Runs a step when no other tab of this browser is in its own step. */
export type Lock = <Result>(step: () => Promise<Result>) => Promise<Result>;

const pick = (changes: PreferenceChanges, names: readonly string[]): PreferenceChanges =>
  Object.fromEntries(Object.entries(changes).filter(([name]) => names.includes(name)));

/**
 * The preferences that the interface shows, and the way to save a change.
 *
 * The server knows only the whole object. So each change reads the newest one
 * first and sends it back with nothing but this change in it. A change of
 * another tab stays, and so does everything that Depaper does not know.
 *
 * The settings page has its entries here too, until the user saves them. Some
 * of them are visible at once, and all are gone when the user takes them back.
 */
export class PreferenceStore {
  private stored: Json;
  /** Changes that the server does not have: they are on their way, failed, or may not be saved. */
  private readonly unsaved = new Map<symbol, PreferenceChanges>();
  /** How many changes this tab has not sent yet. */
  private unsent = 0;
  private entries: PreferenceChanges = {};
  private readonly chosen = new Set<string>();
  private withoutEntries: Json;
  private shown: Json;
  /** False for a user who may not save, and also when the preferences could not be loaded. */
  readonly canSave: boolean;
  private readonly server: PreferenceServer;
  private readonly lock: Lock;
  private readonly listeners = new Set<() => void>();
  private last: Promise<unknown> = Promise.resolve();

  /**
   * `canSave` is false for a user without the right, and also when the
   * preferences could not be loaded. A write would then replace the stored
   * object with defaults.
   */
  constructor(stored: Json, canSave: boolean, server: PreferenceServer, lock: Lock = (step) => step()) {
    this.stored = stored;
    this.withoutEntries = stored;
    this.shown = stored;
    this.canSave = canSave;
    this.server = server;
    this.lock = lock;
  }

  /** The object is another one after each change, so React can compare it. */
  readonly current = (): Json => this.shown;

  /** The same without the entries of the settings page. */
  readonly kept = (): Json => this.withoutEntries;

  /** The entries of the settings page that are not saved. */
  readonly tried = (): PreferenceChanges => this.entries;

  /** Whether the user has made this choice in this tab, also one with the value that was there before. */
  hasChosen(name: Preference): boolean {
    return this.chosen.has(name) || Object.hasOwn(this.entries, name);
  }

  readonly subscribe = (listener: () => void): (() => void) => {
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
    // The settings page can have an entry for the same preference. What the user does last counts.
    this.entries = without(this.entries, changes);
    this.choose(changes);
    this.show();
    if (!this.canSave) return;
    this.stored = await this.send(changes);
    this.unsaved.delete(own);
    this.show();
  }

  /** Adds entries of the settings page. They stay until `saveTried` or `takeBack`. */
  tryOut(changes: PreferenceChanges): void {
    this.entries = { ...this.entries, ...changes };
    this.show();
  }

  /** Takes one entry of the settings page back, or all of them. */
  takeBack(name?: Preference): void {
    this.entries = name ? without(this.entries, { [name]: undefined }) : {};
    this.show();
  }

  /** Saves all entries of the settings page together. They stay entries when the server does not take them. */
  async saveTried(): Promise<void> {
    const sent = this.entries;
    // An older change that the server has refused must not cover them. One that comes from now on is newer.
    const before = [...this.unsaved];
    this.stored = await this.send(sent);
    for (const [key, older] of before) if (this.unsaved.has(key)) this.unsaved.set(key, without(older, sent));
    this.choose(sent);
    // What the user has changed in the meantime is still an entry.
    const isSent = ([name, value]: [string, unknown]) => sent[name as Preference] === value;
    this.entries = Object.fromEntries(Object.entries(this.entries).filter((entry) => !isSent(entry)));
    this.show();
  }

  /** Puts the changes into the newest object of the server. */
  private send(changes: PreferenceChanges): Promise<Json> {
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
    return save;
  }

  /** Whether a closed tab would lose a change. A change that is on its way arrives in any case. */
  readonly hasUnsent = (): boolean => this.unsent > 0;

  /** Shows what another tab has saved. */
  async refresh(): Promise<void> {
    await this.last;
    this.stored = await this.server.read();
    this.show();
  }

  private choose(changes: PreferenceChanges): void {
    for (const name of Object.keys(changes)) this.chosen.add(name);
  }

  private show(): void {
    this.withoutEntries = [...this.unsaved.values()].reduce(withChanges, this.stored);
    const visible = pick(this.entries, visibleAtOnce);
    this.shown = Object.keys(visible).length
      ? withChanges(this.withoutEntries, visible)
      : this.withoutEntries;
    for (const listener of this.listeners) listener();
  }
}

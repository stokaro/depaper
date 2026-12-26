import {
  type Base,
  forNewest,
  hasValue,
  type Json,
  onTheSide,
  type Preference,
  type PreferenceChanges,
  type PreferenceValue,
  visibleAtOnce,
  withChanges,
  without,
} from './table.ts';

export interface PreferenceServer {
  /** Reads the object that is stored now. */
  read: () => Promise<Json>;
  /** Replaces the whole stored object. */
  write: (preferences: Json) => Promise<void>;
  /** Whether no answer came. After a write, the server can have the object or not. */
  isUnanswered: (error: unknown) => boolean;
  /** Ends when the server answers again. */
  whenBack: () => Promise<void>;
}

/** Runs a step when no other tab of this browser is in its own step. */
export type Lock = <Result>(step: () => Promise<Result>) => Promise<Result>;

const entriesOf = (changes: PreferenceChanges) => Object.entries(changes) as [Preference, never][];

const filtered = (
  changes: PreferenceChanges,
  isWanted: (name: Preference, value: never) => boolean,
): PreferenceChanges =>
  Object.fromEntries(entriesOf(changes).filter(([name, value]) => isWanted(name, value)));

/**
 * The preferences that the interface shows, and the way to save a change.
 *
 * The server knows only the whole object. So each change reads the newest one
 * first and sends it back with nothing but this change in it. A change of
 * another tab stays, and so does everything that Depaper does not know. This
 * also holds for the single entries of a list, see `forNewest`.
 *
 * The settings page has its entries here too, until the user saves them. Some
 * of them are visible at once, and all are gone when the user takes them back.
 */
export class PreferenceStore {
  private stored: Json;
  /** Changes on their way to the server, and those of a user who may not save. */
  private readonly unsaved = new Map<symbol, PreferenceChanges>();
  /** Changes that the server did not take. They stay visible until the next load of the page. */
  private refused: PreferenceChanges[] = [];
  /** How many changes this tab has not sent yet. */
  private unsent = 0;
  private entries: PreferenceChanges = {};
  /** What the user saw when they made an entry. */
  private bases = new Map<Preference, Base>();
  private hasOpenEntries = false;
  /** The entries that a save has sent. Until its end, nobody knows which value the server has. */
  private sending: PreferenceChanges = {};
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

  /** What the server has, with the changes that are on their way to it. */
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
   *
   * `isEntry` is for a page that keeps its own entries, with buttons to save and to discard them. A change that the
   * server has refused is then no longer visible, because the page still has it.
   */
  async change(changes: PreferenceChanges, { isEntry = false } = {}): Promise<void> {
    const base = { stored: this.stored, seen: this.shown };
    // An older value of the same preference may have failed. It must not cover this one.
    this.supersede([...this.unsaved.keys()], changes);
    const own = Symbol();
    this.unsaved.set(own, changes);
    // The settings page can have an entry for the same preference. What the user does last counts.
    this.entries = without(this.entries, changes);
    this.choose(changes);
    this.show();
    if (!this.canSave) return;
    try {
      this.stored = await this.send(changes, () => base);
    } catch (error) {
      const left = this.unsaved.get(own);
      if (left && !isEntry) this.refused = [...this.refused, left];
      this.unsaved.delete(own);
      // The server can have it all the same. Then the page must show it.
      if (isEntry && this.server.isUnanswered(error)) void this.lookAgain();
      if (this.hasOpenEntries) this.takeRefused();
      this.show();
      throw error;
    }
    this.unsaved.delete(own);
    this.show();
  }

  /**
   * Begins the entries of the settings page. The returned function ends them, and everything that is not saved
   * is gone. A change that the server has refused before is an entry too, so that the user can save it here.
   */
  openEntries(): () => void {
    this.hasOpenEntries = true;
    this.takeRefused();
    this.show();
    return () => {
      this.hasOpenEntries = false;
      this.takeBack();
    };
  }

  /** Adds entries of the settings page. They stay until `saveTried` or `takeBack`. */
  tryOut(changes: PreferenceChanges): void {
    for (const name of Object.keys(changes) as Preference[]) {
      if (!Object.hasOwn(this.entries, name))
        this.bases.set(name, { stored: this.stored, seen: this.withoutEntries });
    }
    this.entries = { ...this.entries, ...changes };
    this.show();
  }

  /**
   * Takes all entries of the settings page back, or the one of a preference that has its kept `value` again.
   * While a save has sent another value for it, the kept one is a new entry.
   */
  takeBack(): void;
  takeBack<Name extends Preference>(name: Name, value: PreferenceValue<Name>): void;
  takeBack(name?: Preference, value?: unknown): void {
    if (name === undefined) this.entries = {};
    else if (Object.hasOwn(this.sending, name)) this.entries = { ...this.entries, [name]: value };
    else this.entries = filtered(this.entries, (entry) => entry !== name);
    this.show();
  }

  /**
   * Saves all entries of the settings page together. They stay entries when the server does not take them. If
   * no answer comes, this waits for the server and looks what it has. So the end always says the truth.
   */
  async saveTried(): Promise<void> {
    const sent = this.entries;
    // An older change that is on its way or was refused must not cover them. One that comes from now on is newer.
    const older = [...this.unsaved.keys()];
    let merged: PreferenceChanges | undefined;
    this.sending = sent;
    const bases = new Map(this.bases);
    // An entry that changes during the save has these values before it.
    for (const [name, { stored, seen }] of bases)
      this.bases.set(name, { stored, seen: withChanges(seen, sent) });
    try {
      this.stored = await this.send(sent, this.baseIn(bases), (changes) => {
        merged = changes;
      });
    } catch (error) {
      if (!merged || !this.server.isUnanswered(error)) throw error;
      this.stored = await this.newest();
      if (!entriesOf(merged).every(([name, value]) => hasValue(this.stored, name, value))) throw error;
    } finally {
      this.sending = {};
      this.show();
    }
    this.supersede(older, sent);
    this.choose(sent);
    this.settle();
  }

  private baseIn(bases: ReadonlyMap<Preference, Base>): (name: Preference) => Base {
    return (name) => bases.get(name) ?? { stored: this.stored, seen: this.withoutEntries };
  }

  /** Puts the changes into the newest object of the server. `onSent` gets them as they are in this object. */
  private send(
    changes: PreferenceChanges,
    baseOf: (name: Preference) => Base,
    onSent?: (changes: PreferenceChanges) => void,
  ): Promise<Json> {
    this.unsent += 1;
    // One after the other, or the second would read what the first has not written yet.
    const save = this.last.then(() =>
      this.lock(async () => {
        const stored = await this.server.read().finally(() => {
          this.unsent -= 1;
        });
        const merged = forNewest(changes, baseOf, stored);
        const next = withChanges(stored, merged);
        onSent?.(merged);
        await this.server.write(next);
        return next;
      }),
    );
    this.last = save.catch(() => {});
    return save;
  }

  /** The object of the server, as soon as it answers again. */
  private async newest(): Promise<Json> {
    for (;;) {
      await this.server.whenBack();
      try {
        return await this.server.read();
      } catch (error) {
        if (!this.server.isUnanswered(error)) throw error;
      }
    }
  }

  private async lookAgain(): Promise<void> {
    await this.server.whenBack();
    await this.refresh().catch(() => {});
  }

  /** Whether a closed tab would lose a change. A change that is on its way arrives in any case. */
  readonly hasUnsent = (): boolean => this.unsent > 0;

  /** Shows what another tab or another device has saved. */
  async refresh(): Promise<void> {
    await this.last;
    this.stored = await this.server.read();
    this.settle();
  }

  /** What the server has is no entry and no failed change anymore. */
  private settle(): void {
    this.entries = forNewest(this.entries, this.baseIn(this.bases), this.stored);
    for (const name of this.bases.keys()) this.bases.set(name, { stored: this.stored, seen: this.stored });
    const isOpen = (name: Preference, value: never) => !hasValue(this.stored, name, value);
    this.entries = filtered(this.entries, isOpen);
    this.reduceRefused((changes) => filtered(changes, isOpen));
    this.show();
  }

  /** Newer changes take the place of older ones. */
  private supersede(older: symbol[], newer: PreferenceChanges): void {
    for (const key of older) {
      const changes = this.unsaved.get(key);
      if (changes) this.unsaved.set(key, without(changes, newer));
    }
    this.reduceRefused((changes) => without(changes, newer));
  }

  private reduceRefused(rest: (changes: PreferenceChanges) => PreferenceChanges): void {
    this.refused = this.refused.map(rest).filter((changes) => Object.keys(changes).length > 0);
  }

  /** The settings page can save what the server has refused at another place, if it has a field for it. */
  private takeRefused(): void {
    const isOnPage = (name: Preference) => !onTheSide.includes(name);
    for (const changes of this.refused) {
      this.entries = { ...filtered(changes, isOnPage), ...this.entries };
    }
    this.reduceRefused((changes) => filtered(changes, (name) => !isOnPage(name)));
  }

  private choose(changes: PreferenceChanges): void {
    for (const name of Object.keys(changes)) this.chosen.add(name);
  }

  private show(): void {
    this.withoutEntries = [...this.unsaved.values()].reduce(withChanges, this.stored);
    const visible = filtered(this.entries, (name) => visibleAtOnce.includes(name));
    this.shown = [...this.refused, visible].reduce(withChanges, this.withoutEntries);
    for (const listener of this.listeners) listener();
  }
}

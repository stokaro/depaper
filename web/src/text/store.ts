import type { Language } from './catalog.ts';
import type { Wishes } from './languages.ts';

/** The language of the interface. It changes without a reload, so nothing that the user has typed gets lost. */
export class LanguageStore {
  private shown: Language;
  private readonly load: (wishes: Wishes) => Promise<Language>;
  private readonly listeners = new Set<() => void>();
  private newest = 0;

  constructor(first: Language, load: (wishes: Wishes) => Promise<Language>) {
    this.shown = first;
    this.load = load;
  }

  readonly current = (): Language => this.shown;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  async change(wishes: Wishes): Promise<void> {
    this.newest += 1;
    const own = this.newest;
    const language = await this.load(wishes);
    if (own !== this.newest) return;
    this.shown = language;
    for (const listener of this.listeners) listener();
  }
}

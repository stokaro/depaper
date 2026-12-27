import type { Language, Texts } from './catalog.ts';
import type { Wishes } from './languages.ts';

/** A language with the texts of some parts, and the way to those of the others. */
export interface Loaded {
  language: Language;
  read: (part: string) => Promise<Texts>;
}

/**
 * The language of the interface. It changes without a reload, so nothing that the user has typed gets lost. The
 * start of the interface has its texts at once, and each part that loads later brings its own ones.
 */
export class LanguageStore {
  private shown: Loaded;
  private readonly load: (wishes: Wishes, parts: readonly string[]) => Promise<Loaded>;
  private readonly parts = new Set<string>();
  private readonly listeners = new Set<() => void>();
  private newest = 0;

  constructor(first: Loaded, load: (wishes: Wishes, parts: readonly string[]) => Promise<Loaded>) {
    this.shown = first;
    this.load = load;
  }

  readonly current = (): Language => this.shown.language;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Loads the texts of a part. It must not appear before that. */
  async need(part: string): Promise<void> {
    while (!this.parts.has(part)) {
      const { shown } = this;
      const texts = await shown.read(part);
      // Another language can have come in the meantime, without the texts of this part.
      if (shown !== this.shown) continue;
      shown.language.add(texts);
      this.parts.add(part);
    }
  }

  /** Changes the language when all its texts are there. If they do not arrive, the language stays as it is. */
  async change(wishes: Wishes): Promise<void> {
    this.newest += 1;
    const own = this.newest;
    for (;;) {
      const parts = [...this.parts];
      const next = await this.load(wishes, parts);
      if (own !== this.newest) return;
      // A part has appeared in the meantime, in the old language.
      if (parts.length < this.parts.size) continue;
      this.shown = next;
      for (const listener of this.listeners) listener();
      return;
    }
  }
}

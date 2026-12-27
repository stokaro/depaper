/** Which keys do something at the moment. Parts of the page add their keys with `useKeys`. */

/** The keys that have a function on their own. Forward and Back are the arrows in the direction of reading. */
type Sign =
  | 'a'
  | 'b'
  | 'c'
  | 'd'
  | 'e'
  | 'f'
  | 'g'
  | 'h'
  | 'i'
  | 'j'
  | 'k'
  | 'l'
  | 'm'
  | 'n'
  | 'o'
  | 'p'
  | 'q'
  | 'r'
  | 's'
  | 't'
  | 'u'
  | 'v'
  | 'w'
  | 'x'
  | 'y'
  | 'z'
  | '/'
  | '?';

/** `Mod` is Ctrl, and Cmd on a Mac. */
export type Key = Sign | 'Escape' | `Mod+${Sign | 'Forward' | 'Back' | 'Enter'}` | `Mod+Shift+${Sign}`;

export interface KeyAction {
  key: Key;
  /** What the key does, for the list of keys. */
  meaning: string;
  run: () => void;
}

export interface KeyGroup {
  name: string;
  actions: KeyAction[];
}

type Place = 'page' | 'everywhere';

/** A key of the page wins over one that works everywhere. */
export class KeyRegistry {
  readonly #entries = new Set<{ place: Place; read: () => KeyGroup }>();

  /** `read` gives the newest actions. Returns the function that takes the keys away. */
  add(place: Place, read: () => KeyGroup): () => void {
    const entry = { place, read };
    this.#entries.add(entry);
    return () => void this.#entries.delete(entry);
  }

  /** All keys that work now, the ones of the page first. Parts with the same name are one group. */
  list(places: readonly Place[] = ['page', 'everywhere']): KeyGroup[] {
    const groups = new Map<string, KeyAction[]>();
    for (const place of places) {
      for (const entry of this.#entries) {
        if (entry.place !== place) continue;
        const { name, actions } = entry.read();
        groups.set(name, [...(groups.get(name) ?? []), ...actions]);
      }
    }
    return [...groups].map(([name, actions]) => ({ name, actions })).filter(({ actions }) => actions.length);
  }

  find(key: Key, places?: readonly Place[]): KeyAction | undefined {
    return this.list(places)
      .flatMap(({ actions }) => actions)
      .find((action) => action.key === key);
  }
}

export type KeyPress = Pick<
  KeyboardEvent,
  'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'getModifierState'
>;

/** The name of a pressed key, or nothing if no part of the interface can ask for it. */
export function keyOf(press: KeyPress, { isMac, isMirrored }: { isMac: boolean; isMirrored: boolean }) {
  const { code, ctrlKey, metaKey, altKey, shiftKey } = press;
  const isPlain = !ctrlKey && !metaKey;
  const isMod = isMac ? metaKey && !ctrlKey : ctrlKey && !metaKey;
  // The question mark of Arabic keyboards.
  let key = press.key === '؟' ? '?' : press.key;
  if (key === 'Escape') return isPlain && !altKey && !shiftKey ? 'Escape' : undefined;
  // Some keyboards need AltGr for these signs, and Windows says Ctrl and Alt then.
  if (key === '?' || key === '/') return isPlain || (ctrlKey && altKey) ? key : undefined;
  // With AltGr, a letter is another one, such as the Polish ą. Not every browser says Alt then.
  if (altKey || press.getModifierState('AltGraph')) return undefined;
  if (key === 'ArrowRight' || key === 'ArrowLeft') {
    if (!isMod || shiftKey) return undefined;
    return (key === 'ArrowRight') === isMirrored ? 'Mod+Back' : 'Mod+Forward';
  }
  if (key === 'Enter') return isMod && !shiftKey ? 'Mod+Enter' : undefined;
  key = key.toLowerCase();
  // In another alphabet, the place of the key on the keyboard counts.
  if (/^\p{L}$/u.test(key) && !/^[a-z]$/.test(key)) key = /^Key([A-Z])$/.exec(code)?.[1]?.toLowerCase() ?? '';
  if (!/^[a-z]$/.test(key)) return undefined;
  if (isMod) return `Mod+${shiftKey ? 'Shift+' : ''}${key}` as Key;
  return isPlain && !shiftKey ? (key as Key) : undefined;
}

/** A sign without Ctrl. The user can switch these off, because speech input can press them by accident. */
export const isSingle = (key: Key): boolean => key.length === 1;

/** Milliseconds between two letters of one text. */
const pause = 700;

/**
 * Knows whether a letter is part of a text. A page can go away while somebody types, for example after "Save
 * and open next". The field is gone then, and the rest of the text must not open other pages.
 */
export class TextFlow {
  #last = -Infinity;

  /** `isText` says that a field takes the letter, or would take it if its page did not go away. */
  takes(event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'timeStamp'>, isText: boolean): boolean {
    if (/^(?:Escape|Enter|Tab|Arrow)/.test(event.key)) this.#last = -Infinity;
    if (event.key.length > 1 || event.ctrlKey || event.metaKey) return false;
    if (!isText && event.timeStamp - this.#last > pause) return false;
    this.#last = event.timeStamp;
    return true;
  }
}

const typing = [
  'textarea',
  'select',
  'input:not([type="checkbox"], [type="radio"], [type="button"], [type="submit"], [type="range"])',
  '[contenteditable]:not([contenteditable="false"])',
  '[role="textbox"], [role="searchbox"], [role="combobox"], [role="spinbutton"]',
  // A letter on a list box or on a closed selection field chooses an entry.
  '[role="listbox"], [aria-haspopup="listbox"]',
].join();

export const isField = (target: EventTarget | null): boolean =>
  target instanceof Element && target.closest(typing) !== null;

/** Something that can come between two fields while the user types from one to the next. */
export const isBetweenFields = (target: EventTarget | null): boolean =>
  target instanceof Element && target.closest('[data-between-fields]') !== null;

/** Whether a key belongs to the field with the focus. */
export const belongsToField = (key: Key, target: EventTarget | null): boolean =>
  isField(target) && (!key.startsWith('Mod+') || key === 'Mod+Forward' || key === 'Mod+Back');

/**
 * Dialogs, open menus and open choices. The short messages at the edge are dialogs too, but the page goes on
 * behind them. A list box can also be a part of the page. React Aria marks each popover with its trigger.
 */
const covers = [
  '[role="dialog"], [role="alertdialog"]:not([aria-modal="false"])',
  '[role="menu"], [data-trigger] [role="listbox"]',
].join();

/** Whether something is open above the page that has to close first. */
export const isCovered = (key: Key): boolean =>
  document.querySelector(covers) !== null ||
  (key === 'Escape' && document.querySelector('[data-takes-escape]') !== null);

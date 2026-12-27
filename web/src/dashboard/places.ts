/**
 * How high the documents of each view on the dashboard were the last time (#153). A block has this place before its
 * documents are there, so a view that needs long does not move the others.
 */

import { basePath } from '../address.ts';
import type { Form } from '../documents/display.ts';

export interface Place {
  form: Form;
  /** Pixels. Cards need more lines in a narrow window. */
  width: number;
  height: number;
}

export type Places = Readonly<Record<string, Place>>;

/** Pixels. A bar for scrolling can come and go. */
const sameWidth = 20;

/** The last height, if the block looks the same as then. Before the page has a size, there is no width. */
export function heightFor(
  place: Place | undefined,
  form: Form,
  width: number | undefined,
): number | undefined {
  if (place?.form !== form) return undefined;
  const isSame = form === 'table' || width === undefined || Math.abs(place.width - width) <= sameWidth;
  return isSame ? place.height : undefined;
}

const isPlace = (value: unknown): value is Place => {
  const { form, width, height } = (value ?? {}) as Partial<Place>;
  return typeof form === 'string' && [width, height].every((one) => typeof one === 'number' && one >= 0);
};

/** Another version may have written it, and a user can change it by hand. */
export function readPlaces(stored: string | null): Places {
  try {
    const places = Object.entries<unknown>(JSON.parse(stored ?? '{}') ?? {});
    return Object.fromEntries(places.filter((entry): entry is [string, Place] => isPlace(entry[1])));
  } catch {
    return {};
  }
}

const keyFor = (user: number) => `depaper ${basePath} ${user} dashboard`;

export function storedPlaces(user: number): Places {
  // A browser can refuse the storage. Then each visit begins with a guess.
  try {
    return readPlaces(localStorage.getItem(keyFor(user)));
  } catch {
    return {};
  }
}

/** Only the views that are on the dashboard keep a place. */
export function storePlace(user: number, view: number, place: Place, shown: readonly number[]): void {
  try {
    const others = Object.entries(storedPlaces(user)).filter(([id]) => shown.includes(Number(id)));
    const next = { ...Object.fromEntries(others), [view]: place };
    localStorage.setItem(keyFor(user), JSON.stringify(next));
  } catch {}
}

/**
 * When a block can show its documents. Without the names of tags and correspondents, a row can be lower than it gets
 * later. So a block waits for them, but not for long, and then it is `early`.
 */
export type Readiness = 'complete' | 'early';

/** The blocks that show their documents, and whether each one keeps the place that it had while it was waiting. */
export type Shown = ReadonlyMap<number, boolean>;

/**
 * Nothing moves that somebody can see already. Blocks that appear in the same moment take the height of their
 * documents. One that comes after another one below it keeps its place, and so does an early one, because it would
 * grow with the names. `failed` has the blocks that show an error, and nobody wants its button to move either.
 */
export function showing(
  order: readonly number[],
  shown: Shown,
  ready: ReadonlyMap<number, Readiness>,
  failed: readonly number[] = [],
): Shown {
  const next = order.filter((id) => ready.has(id) && !shown.has(id));
  if (!next.length) return shown;
  const isFollowed = (id: number) =>
    order.slice(order.indexOf(id) + 1).some((other) => shown.has(other) || failed.includes(other));
  return new Map([
    ...shown,
    ...next.map((id): [number, boolean] => [id, ready.get(id) === 'early' || isFollowed(id)]),
  ]);
}

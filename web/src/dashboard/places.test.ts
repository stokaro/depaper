import { describe, expect, it, vi } from 'vitest';

vi.mock('../address.ts', () => ({ basePath: '/' }));

import { heightFor, type Readiness, readPlaces, type Shown, showing } from './places.ts';

it('a block has its last height if it looks the same', () => {
  const place = { form: 'smallCards', width: 900, height: 480 } as const;
  expect(heightFor(place, 'smallCards', 890)).toBe(480);
  expect(heightFor(place, 'smallCards', 360)).toBeUndefined();
  expect(heightFor(place, 'smallCards', undefined)).toBe(480);
  expect(heightFor(place, 'table', 900)).toBeUndefined();
  expect(heightFor({ ...place, form: 'table' }, 'table', 360)).toBe(480);
  expect(heightFor(undefined, 'table', 900)).toBeUndefined();
});

it('something else in the storage does not stop the page', () => {
  const place = { form: 'table', width: 900, height: 480 };
  expect(readPlaces(JSON.stringify({ 1: place, 2: 'x', 3: { ...place, height: '480' }, 4: null }))).toEqual({
    1: place,
  });
  for (const stored of [null, 'null', '[', '7']) expect(readPlaces(stored)).toEqual({});
});

describe('the documents of a block', () => {
  const order = [1, 2, 3];
  const ready = (...ids: number[]) => new Map(ids.map((id): [number, Readiness] => [id, 'complete']));
  const nothing: Shown = new Map();

  it('have their own height if they appear together with the others, or before the ones below', () => {
    expect([...showing(order, nothing, ready(3, 1, 2))]).toEqual([
      [1, false],
      [2, false],
      [3, false],
    ]);
    const first = showing(order, nothing, ready(1));
    expect(showing(order, first, ready(1, 2)).get(2)).toBe(false);
  });

  it('keep the place of the block if one below shows something already', () => {
    const last = showing(order, nothing, ready(3));
    const all = showing(order, last, ready(1, 2, 3));
    expect([...all]).toEqual([
      [3, false],
      [1, true],
      [2, true],
    ]);
    // It stays so until the page closes.
    expect(showing(order, all, ready(1, 2, 3))).toBe(all);
    expect(showing(order, nothing, ready(1), [2]).get(1)).toBe(true);
    expect(showing(order, nothing, ready(3), [2]).get(3)).toBe(false);
  });

  it('keep the place of the block if their names are missing', () => {
    expect(showing(order, nothing, new Map([[3, 'early']])).get(3)).toBe(true);
  });
});

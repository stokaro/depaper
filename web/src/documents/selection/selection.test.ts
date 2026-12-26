import { describe, expect, it, vi } from 'vitest';
import {
  countOf,
  everything,
  isChosen,
  matching,
  nothing,
  SelectionStore,
  withChanges,
} from './selection.ts';

const some = (...ids: number[]) => ({ isAll: false, ids: new Set(ids) });
const allBut = (...ids: number[]) => ({ isAll: true, ids: new Set(ids) });
const clicks = (...ids: number[]) => new Map(ids.map((id) => [Math.abs(id), id > 0]));

/** An archive with the documents 1 to 10. A filter `tag=...` has the IDs of its documents. */
const ask = vi.fn(async (filters: Readonly<Record<string, string>>, among?: readonly number[]) => {
  const matches = filters.tag?.split(',').map(Number) ?? [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
  return among ? matches.filter((id) => among.includes(id)) : matches;
});

describe('a choice', () => {
  it('has single documents, or all without some', () => {
    expect(withChanges(nothing, clicks(3, 7))).toEqual(some(3, 7));
    expect(withChanges(some(3, 7), clicks(-3, 5))).toEqual(some(7, 5));
    expect(withChanges(everything, clicks(-3))).toEqual(allBut(3));
    expect(withChanges(allBut(3, 4), clicks(3))).toEqual(allBut(4));
    expect([countOf(some(3, 7), 60), countOf(everything, 60), countOf(allBut(3), 60)]).toEqual([2, 60, 59]);
    expect(isChosen(allBut(3), 3)).toBe(false);
    expect(isChosen(allBut(3), 4)).toBe(true);
  });

  it.each([
    ['single documents', some(1, 2, 3, 4, 5), {}, { tag: '2,4,8' }, some(2, 4)],
    ['everything in the archive', everything, {}, { tag: '2,4,8' }, everything],
    ['the archive without two', allBut(2, 3), {}, { tag: '2,4,8' }, allBut(2)],
    ['everything with a tag', everything, { tag: '1,2,4' }, { tag: '2,4,8' }, some(2, 4)],
    ['a tag without one', allBut(2), { tag: '1,2,4' }, { tag: '2,4,8' }, some(4)],
    ['a tag, and then no filter', allBut(2), { tag: '1,2,4' }, {}, some(1, 4)],
    ['the same filter again', allBut(2, 3), { tag: '1,2,4' }, { tag: '1,2,4' }, allBut(2)],
  ])('keeps what matches the new filter: %s', async (_, chosen, before, now, left) => {
    expect(await matching(chosen, before, now, ask)).toEqual(left);
  });

  it('keeps the order of the clicks, because joined documents have it', async () => {
    const { ids } = await matching(some(5, 1, 4, 2), {}, { tag: '1,2,3,4' }, ask);
    expect([...ids]).toEqual([1, 4, 2]);
  });
});

describe('the choice of the list', () => {
  const start = (filters = {}) => {
    const store = new SelectionStore(ask);
    ask.mockClear();
    store.follow(filters, 'first', 1, 10);
    return store;
  };
  const ready = (store: SelectionStore) => vi.waitFor(() => expect(store.current().state).toBe('ready'));

  it('is not compared with another page of the same list', () => {
    const store = start();
    store.change(clicks(1, 2));
    store.follow({}, 'second', 9, 10);
    store.follow({}, 'first', 9, 10);
    expect(store.current()).toEqual({ chosen: some(1, 2), state: 'ready' });
    expect(ask).not.toHaveBeenCalled();
  });

  it('is compared again when the same page has a newer answer', async () => {
    const store = start({ tag: '1,2,3' });
    store.change(clicks(1, 2));
    ask.mockResolvedValueOnce([2]);
    store.follow({ tag: '1,2,3' }, 'first', 2, 10);
    expect(store.current().state).toBe('checking');
    await ready(store);
    expect(store.current().chosen).toEqual(some(2));
  });

  it('keeps the clicks during a check', async () => {
    const store = start();
    store.change(clicks(1, 2, 3));
    store.follow({ tag: '2,3,4' }, 'filtered', 2, 10);
    store.change(clicks(4, -3));
    expect(store.current().chosen).toEqual(some(1, 2, 4));
    await ready(store);
    expect(store.current().chosen).toEqual(some(2, 4));
  });

  it('is right for the last filter when two follow each other', async () => {
    const store = start({ tag: '1,2,3,4' });
    store.replace(everything);
    store.follow({ tag: '2,3,4' }, 'filtered', 2, 10);
    store.follow({ tag: '3,4,5' }, 'other', 3, 10);
    await ready(store);
    expect(store.current().chosen).toEqual(some(3, 4));
  });

  it('is no whole list any more when nothing is left of it, so a later document is not chosen', async () => {
    // Another tab has deleted everything.
    const store = start({ tag: '1,2,3' });
    store.replace(everything);
    store.follow({ tag: '' }, 'first', 2, 3);
    await ready(store);
    store.replace(everything);
    store.follow({ tag: '' }, 'first', 3, 0);
    expect(store.current()).toEqual({ chosen: nothing, state: 'ready' });
    store.follow({ tag: '' }, 'first', 4, 1);
    await ready(store);
    expect(store.current().chosen).toEqual(nothing);
  });

  it('is empty when the user takes out one after the other, or when only the ones without a choice stay', async () => {
    const store = start({ tag: '1,2' });
    store.follow({ tag: '1,2' }, 'first', 2, 2);
    await ready(store);
    store.replace(everything);
    store.change(clicks(-1));
    expect(store.current().chosen).toEqual(allBut(1));
    store.change(clicks(-2));
    expect(store.current().chosen).toEqual(nothing);

    store.replace(everything);
    store.change(clicks(-1));
    ask.mockResolvedValueOnce([1]);
    store.follow({ tag: '1,2' }, 'first', 3, 1);
    await ready(store);
    expect(store.current().chosen).toEqual(nothing);
  });

  it('can have the whole list of a filter whose number nobody knows yet', () => {
    const store = start({ tag: '1' });
    store.follow({ tag: '1' }, 'first', 2, 0);
    store.replace(everything, { tag: '2' });
    expect(store.current().chosen).toEqual(everything);
  });

  it('says that the check has failed, and tries it again', async () => {
    const store = start();
    store.change(clicks(1, 2));
    ask.mockRejectedValueOnce(new Error('away'));
    store.follow({ tag: '2,3' }, 'filtered', 2, 10);
    await vi.waitFor(() => expect(store.current().state).toBe('failed'));
    store.change(clicks(3));
    void store.compare();
    await ready(store);
    expect(store.current().chosen).toEqual(some(2, 3));
  });

  it('does not wait when the user starts anew', async () => {
    const store = start();
    store.change(clicks(1, 2));
    store.follow({ tag: '2,3' }, 'filtered', 2, 10);
    store.replace(nothing);
    expect(store.current()).toEqual({ chosen: nothing, state: 'ready' });
    await Promise.resolve();
    expect(store.current().chosen).toEqual(nothing);
  });
});

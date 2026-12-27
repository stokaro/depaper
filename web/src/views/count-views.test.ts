import { QueryClient, QueryObserver } from '@tanstack/react-query';
import { expect, it, vi } from 'vitest';

vi.mock('../address.ts', () => ({
  basePath: 'http://localhost/',
  pageAddress: (path: string) => `http://localhost/${path}`,
  readCookie: () => undefined,
}));
vi.mock('../start/app.tsx', () => ({}));

import { tellNumber } from './count-views.ts';
import type { View } from './state.ts';
import { type CountedView, stillRight, type ViewCounts, viewNumbers } from './use-numbers.ts';

it('the number of an open view leaves the others as old as they are', async () => {
  const queries = new QueryClient();
  const queryKey = [viewNumbers];
  let answer: ViewCounts = { counts: { 1: 8, 2: 20 }, next: 0 };
  const queryFn = vi.fn(async () => answer);
  const look = { queryKey, queryFn, staleTime: Number.POSITIVE_INFINITY };
  const observer = new QueryObserver(queries, look);
  observer.subscribe(() => {});
  await vi.waitFor(() => expect(observer.getCurrentResult().data?.counts).toEqual({ 1: 8, 2: 20 }));
  // Nobody looks at the tab when a message comes. The open view loads its list there.
  observer.setOptions({ ...look, enabled: false });
  await queries.invalidateQueries({ queryKey });
  const { dataUpdatedAt } = observer.getCurrentResult();
  const view = { id: 1, filter_rules: [], sort_field: 'created', sort_reverse: true } as unknown as View;
  tellNumber(queries, view, 9, Date.now());
  expect(observer.getCurrentResult().data?.counts).toEqual({ 1: 9, 2: 20 });
  expect(observer.getCurrentResult().dataUpdatedAt).toBe(dataUpdatedAt);
  expect(queryFn).toHaveBeenCalledTimes(1);
  answer = { counts: { 1: 9, 2: 21 }, next: 0 };
  observer.setOptions(look);
  await vi.waitFor(() => expect(observer.getCurrentResult().data?.counts).toEqual({ 1: 9, 2: 21 }));
  observer.destroy();
});

it('a view with other filters loses its old number at once, and the others keep theirs', () => {
  const view = (id: number, value: string): CountedView => ({
    id,
    filter_rules: [{ rule_type: 0, value }],
    sort_field: 'created',
    sort_reverse: true,
  });
  const known = { counts: { 1: 8, 2: 20 }, next: 5 };
  const before = [view(1, 'bill'), view(2, 'letter'), view(3, 'slow')];
  const now = [view(1, 'bill'), view(2, 'card'), view(3, 'slow'), view(4, 'new')];
  expect(stillRight(known, before, now)).toEqual({ counts: { 1: 8 }, next: 5 });
});

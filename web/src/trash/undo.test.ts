import { expect, it, vi } from 'vitest';

vi.mock('../address.ts', () => ({
  basePath: 'http://localhost/',
  pageAddress: (path: string) => `http://localhost/${path}`,
  apiAddress: (path: string) => `http://localhost${path}`,
  readCookie: () => undefined,
}));

import { RequestError } from '../api/client.ts';
import { bringBack } from './undo.ts';

const many = Array.from({ length: 450 }, (_, index) => index + 1);

/** A trash that restores a portion only as a whole, as the server does. */
function trashWith(ids: readonly number[]) {
  const there = new Set(ids);
  const portions: number[] = [];
  const ask = async () => [...there];
  const send = async (part: number[]) => {
    portions.push(part.length);
    if (part.some((id) => !there.has(id))) throw refusal(400);
    for (const id of part) there.delete(id);
    return part;
  };
  return { there, portions, ask, send };
}

const refusal = (status: number) => new RequestError(status, {});

it('restores all others when one document is not in the trash any more', async () => {
  const trash = trashWith(many.filter((id) => id !== 250));
  expect(await bringBack(many, trash.ask, trash.send)).toEqual({ done: 449, left: [] });
  expect(trash.portions).toEqual([200, 200, 49]);
  expect(await bringBack([1, 2], trash.ask, trash.send)).toEqual({ done: 0, left: [] });
});

it('goes on when somebody else restores a document in between', async () => {
  const trash = trashWith(many);
  const send = async (part: number[]) => {
    if (trash.portions.length === 1) trash.there.delete(300);
    return trash.send(part);
  };
  expect(await bringBack(many, trash.ask, send)).toEqual({ done: 449, left: [] });
  expect(trash.portions).toEqual([200, 200, 200, 49]);
});

it('says how many are back when a later portion fails, and which ones are left', async () => {
  const trash = trashWith(many);
  const send = (part: number[]) => (trash.portions.length ? Promise.reject(refusal(403)) : trash.send(part));
  const { done, left, error } = await bringBack(many, trash.ask, send);
  expect([done, left]).toEqual([200, many.slice(200)]);
  expect(error).toMatchObject({ kind: 'forbidden' });
});

it('counts a portion whose answer got lost', async () => {
  const trash = trashWith(many);
  const send = async (part: number[]) => {
    const isLost = trash.portions.length === 1;
    const answer = await trash.send(part);
    if (isLost) throw new RequestError(undefined);
    return answer;
  };
  expect(await bringBack(many, trash.ask, send)).toEqual({ done: 450, left: [] });
});

it('stops when nothing is left to try, and forgets no document', async () => {
  const away = () => Promise.reject(new RequestError(undefined));
  expect(await bringBack([1, 2], away, away)).toMatchObject({ done: 0, left: [1, 2] });
});

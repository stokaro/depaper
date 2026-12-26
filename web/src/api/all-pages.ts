import { RequestError } from './failure.ts';

/** The largest page that the server gives. */
const largestPage = 100_000;
/**
 * For lists that can have very many entries. A slow server needs 15 seconds for the numbers of 100,000 documents, and
 * the page does not wait much longer for an answer.
 */
export const quickPage = 25_000;

/** So often the pages are read again when the list changes between them. */
const mostTries = 3;

/** The list has changed each time while the pages were read. So nobody can say what is in it. */
export class ListChanging extends Error {}

interface Page<Item> {
  count: number;
  next?: string | null | undefined;
  results: Item[];
}

/**
 * Everything in a list, in its order. One page is enough for nearly every archive, but not for each one. Then all
 * pages have to belong together: if somebody adds or removes an entry between two of them, one entry could be
 * missing without a word.
 */
export async function allPages<Item extends { id: number }>(
  ask: (page: { page: string; page_size: number }) => Promise<Page<Item>>,
  size = largestPage,
): Promise<Item[]> {
  for (let tries = 0; tries < mostTries; tries += 1) {
    const found = new Map<number, Item>();
    let count: number | undefined;
    let isSame = true;
    for (let page = 1; isSame; page += 1) {
      const answer = await ask({ page: String(page), page_size: size }).catch((error) => {
        // The list has become so short that it does not have this page any more.
        if (page > 1 && error instanceof RequestError && error.kind === 'missing') return undefined;
        throw error;
      });
      if (page === 1 && answer && !answer.next) return answer.results;
      for (const item of answer?.results ?? []) found.set(item.id, item);
      count ??= answer?.count;
      isSame = answer?.count === count;
      if (answer && !answer.next) break;
    }
    if (isSame && found.size === count) return [...found.values()];
  }
  throw new ListChanging();
}

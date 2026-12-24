import { describe, expect, it } from 'vitest';
import { type PreferenceServer, PreferenceStore } from './store.ts';
import { type Json, readPreference } from './table.ts';

/** A server with one stored object. It counts the writes and can refuse them. */
function serverWith(stored: Json) {
  const server = {
    stored,
    writes: 0,
    refuses: false,
    read: async () => structuredClone(server.stored),
    write: async (next: Json) => {
      if (server.refuses) throw new Error('refused');
      server.writes += 1;
      server.stored = next;
    },
  };
  return server satisfies PreferenceServer;
}

const wait = () => new Promise((done) => setTimeout(done, 5));

describe('a changed preference', () => {
  it('is visible at once and stored next to the changes of others', async () => {
    const server = serverWith({ x_other: { a: 1 } });
    const [one, other] = [new PreferenceStore({}, true, server), new PreferenceStore({}, true, server)];
    let calls = 0;
    one.subscribe(() => {
      calls += 1;
    });
    const saved = one.change({ slim_sidebar: true });
    expect(readPreference(one.current(), 'slim_sidebar')).toBe(true);
    expect(calls).toBe(1);
    await saved;
    await other.change({ 'theme.color': '#7722aa' });
    expect(server.stored).toEqual({ x_other: { a: 1 }, slim_sidebar: true, theme: { color: '#7722aa' } });
    expect(readPreference(other.current(), 'slim_sidebar')).toBe(true);
    await one.refresh();
    expect(readPreference(one.current(), 'theme.color')).toBe('#7722aa');
  });

  it('is reported also with the value that it had before', async () => {
    const store = new PreferenceStore({}, true, serverWith({}));
    const changes: unknown[] = [];
    store.subscribe((change) => changes.push(change));
    await store.change({ language: '' });
    expect(changes).toEqual([{ language: '' }, undefined]);
  });

  it('waits for the one before', async () => {
    const server = serverWith({});
    const read = server.read;
    server.read = async () => {
      const answer = await read();
      await wait();
      return answer;
    };
    const store = new PreferenceStore({}, true, server);
    await Promise.all([
      store.change({ slim_sidebar: true }),
      store.change({ tour_complete: true }),
      store.change({ slim_sidebar: false }),
    ]);
    expect(server.stored).toEqual({ slim_sidebar: false, tour_complete: true });
    expect(store.current()).toEqual(server.stored);
  });

  it('reads and writes without another tab between them', async () => {
    const server = serverWith({});
    let last: Promise<unknown> = Promise.resolve();
    const lock = <Result>(step: () => Promise<Result>) => {
      const result = last.then(step);
      last = result.catch(() => {});
      return result;
    };
    const stores = [1, 2, 3].map(() => new PreferenceStore({}, true, server, lock));
    const changes = [{ slim_sidebar: true }, { tour_complete: true }, { notes_enabled: false }];
    await Promise.all(stores.map((store, index) => store.change(changes[index] ?? {})));
    expect(server.stored).toEqual({ slim_sidebar: true, tour_complete: true, notes_enabled: false });
  });

  it('stays visible when the server refuses it, and does not come back with the next one', async () => {
    const server = serverWith({});
    server.refuses = true;
    const store = new PreferenceStore({}, true, server);
    await expect(store.change({ slim_sidebar: true })).rejects.toThrow('refused');
    expect(readPreference(store.current(), 'slim_sidebar')).toBe(true);
    server.refuses = false;
    await store.change({ tour_complete: true });
    expect(server.stored).toEqual({ tour_complete: true });
    expect(readPreference(store.current(), 'slim_sidebar')).toBe(true);
  });

  it('takes the place of an older one that the server has refused', async () => {
    const server = serverWith({});
    server.refuses = true;
    const store = new PreferenceStore({}, true, server);
    const refused = {
      slim_sidebar: true,
      tour_complete: true,
      object_list_sizes: { tags: 50, share_links: 50 },
    } as const;
    await expect(store.change(refused)).rejects.toThrow('refused');
    server.refuses = false;
    await store.change({ slim_sidebar: false, object_list_sizes: { tags: 100 } });
    expect(readPreference(store.current(), 'slim_sidebar')).toBe(false);
    expect(readPreference(store.current(), 'tour_complete')).toBe(true);
    expect(readPreference(store.current(), 'object_list_sizes')).toMatchObject({
      tags: 100,
      share_links: 50,
    });
    // Another tab changes it. Nothing old may hide that.
    server.stored = { slim_sidebar: true, object_list_sizes: { tags: 25 } };
    await store.refresh();
    expect(readPreference(store.current(), 'slim_sidebar')).toBe(true);
    expect(readPreference(store.current(), 'object_list_sizes').tags).toBe(25);
  });

  it('is only visible when nothing may be written', async () => {
    const server = serverWith({ language: 'de-de' });
    const store = new PreferenceStore({}, false, server);
    await store.change({ slim_sidebar: true });
    expect(readPreference(store.current(), 'slim_sidebar')).toBe(true);
    expect(server.writes).toBe(0);
    expect(server.stored).toEqual({ language: 'de-de' });
  });
});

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

  it('is a choice also with the value that it had before', async () => {
    const store = new PreferenceStore({}, true, serverWith({}));
    expect(store.hasChosen('language')).toBe(false);
    await store.change({ language: '' });
    expect(store.hasChosen('language')).toBe(true);
    expect(store.hasChosen('slim_sidebar')).toBe(false);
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

describe('an entry of a form', () => {
  const look = (store: PreferenceStore) => ({
    color: readPreference(store.current(), 'theme.color'),
    slim: readPreference(store.current(), 'slim_sidebar'),
  });

  it('is visible at once, and gone when the user takes it back', () => {
    const server = serverWith({ theme: { color: '#7722aa' } });
    const store = new PreferenceStore(server.stored, true, server);
    store.tryOut({ 'theme.color': '#112233' });
    store.tryOut({ slim_sidebar: true });
    expect(look(store)).toEqual({ color: '#112233', slim: true });
    expect(store.tried()).toEqual({ 'theme.color': '#112233', slim_sidebar: true });
    // The form compares with this one.
    expect(readPreference(store.kept(), 'theme.color')).toBe('#7722aa');
    store.takeBack('theme.color');
    expect(look(store)).toEqual({ color: '#7722aa', slim: true });
    store.takeBack();
    expect(look(store)).toEqual({ color: '#7722aa', slim: false });
    expect(store.tried()).toEqual({});
    expect(server.writes).toBe(0);
  });

  it('has no effect before the save if nobody would see it on the page', () => {
    const store = new PreferenceStore({}, true, serverWith({}));
    store.tryOut({ 'notifications.consumer_failed': false, 'depaper.single_keys': false });
    expect(readPreference(store.current(), 'notifications.consumer_failed')).toBe(true);
    expect(readPreference(store.current(), 'depaper.single_keys')).toBe(true);
    expect(store.tried()).toMatchObject({ 'notifications.consumer_failed': false });
  });

  it('counts as a choice until the user takes it back', () => {
    const store = new PreferenceStore({}, true, serverWith({}));
    store.tryOut({ language: '' });
    expect(store.hasChosen('language')).toBe(true);
    store.takeBack();
    expect(store.hasChosen('language')).toBe(false);
  });

  it('is saved together with all others, in one request', async () => {
    const server = serverWith({ x_other: 1 });
    const store = new PreferenceStore(server.stored, true, server);
    store.tryOut({ 'theme.color': '#112233', documentListSize: 25 });
    store.tryOut({ 'notifications.consumer_success': false });
    await store.saveTried();
    expect(server.writes).toBe(1);
    expect(server.stored).toEqual({
      x_other: 1,
      theme: { color: '#112233' },
      documentListSize: 25,
      notifications: { consumer_success: false },
    });
    expect(store.tried()).toEqual({});
    expect(store.current()).toEqual(server.stored);
    expect(store.hasChosen('documentListSize')).toBe(true);
  });

  it('stays when the server refuses it, and can still be taken back', async () => {
    const server = serverWith({});
    server.refuses = true;
    const store = new PreferenceStore({}, true, server);
    store.tryOut({ slim_sidebar: true });
    await expect(store.saveTried()).rejects.toThrow('refused');
    expect(look(store).slim).toBe(true);
    expect(store.tried()).toEqual({ slim_sidebar: true });
    store.takeBack();
    expect(look(store).slim).toBe(false);
  });

  it('stays when it comes while another save is running', async () => {
    const server = serverWith({});
    const store = new PreferenceStore({}, true, server);
    store.tryOut({ slim_sidebar: true, 'theme.color': '#112233' });
    const saved = store.saveTried();
    store.tryOut({ 'theme.color': '#445566' });
    await saved;
    expect(server.stored).toEqual({ slim_sidebar: true, theme: { color: '#112233' } });
    expect(store.tried()).toEqual({ 'theme.color': '#445566' });
    expect(look(store)).toEqual({ color: '#445566', slim: true });
  });

  it('gives way to a change at another place, for example the button of the navigation', async () => {
    const server = serverWith({});
    const store = new PreferenceStore({}, true, server);
    store.tryOut({ slim_sidebar: true, 'theme.color': '#112233' });
    await store.change({ slim_sidebar: false });
    expect(store.tried()).toEqual({ 'theme.color': '#112233' });
    expect(look(store)).toEqual({ color: '#112233', slim: false });
  });

  it('does not cover a change that came during its save', async () => {
    const server = serverWith({});
    const store = new PreferenceStore({}, true, server);
    store.tryOut({ slim_sidebar: true });
    const saved = store.saveTried();
    const changed = store.change({ slim_sidebar: false });
    const seen: boolean[] = [];
    store.subscribe(() => seen.push(look(store).slim));
    await Promise.all([saved, changed]);
    expect(seen).not.toContain(true);
    expect(server.stored).toEqual({ slim_sidebar: false });
  });

  it('takes the place of an older change that the server has refused', async () => {
    const server = serverWith({});
    server.refuses = true;
    const store = new PreferenceStore({}, true, server);
    await expect(store.change({ slim_sidebar: true })).rejects.toThrow('refused');
    server.refuses = false;
    store.tryOut({ slim_sidebar: false });
    await store.saveTried();
    expect(look(store).slim).toBe(false);
  });
});

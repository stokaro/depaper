import { describe, expect, it, vi } from 'vitest';
import { type PreferenceServer, PreferenceStore } from './store.ts';
import { type Json, readPreference } from './table.ts';

const wait = () => new Promise<void>((done) => setTimeout(done, 5));

const away = new Error('away');

/** A server with one stored object. It counts the writes, and can refuse them or be away. */
function serverWith(stored: Json) {
  const server = {
    stored,
    writes: 0,
    refuses: false,
    /** No answer comes to the next write. It is stored all the same, or it gets lost before that. */
    silence: undefined as 'stored' | 'lost' | undefined,
    read: async () => structuredClone(server.stored),
    write: async (next: Json) => {
      if (server.refuses) throw new Error('refused');
      const { silence } = server;
      server.silence = undefined;
      if (silence !== 'lost') {
        server.writes += 1;
        server.stored = next;
      }
      if (silence) throw away;
    },
    isUnanswered: (error: unknown) => error === away,
    whenBack: wait,
  };
  return server satisfies PreferenceServer;
}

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

  describe('of a list', () => {
    const sidebar = 'saved_views.sidebar_views_visible_ids';
    const listIn = (json: Json) => readPreference(json, sidebar);
    const two = (ids: number[]) => {
      const server = serverWith({ saved_views: { sidebar_views_visible_ids: ids } });
      const open = () => new PreferenceStore(structuredClone(server.stored), true, server);
      return { server, one: open(), other: open() };
    };

    it('keeps what another device has put in, and does not bring back what it has taken out', async () => {
      const { server, one, other } = two([1, 2]);
      await other.change({ [sidebar]: [2, 3] });
      // This tab knows nothing about it.
      await one.change({ [sidebar]: [1, 2, 4] });
      expect(listIn(server.stored)).toEqual([2, 4, 3]);
      expect(listIn(one.current())).toEqual([2, 4, 3]);
      await other.change({ [sidebar]: [3] });
      expect(listIn(server.stored)).toEqual([3, 4]);
    });

    it('takes out what an earlier change is still putting in', async () => {
      const { server, one } = two([1]);
      await Promise.all([one.change({ [sidebar]: [1, 2] }), one.change({ [sidebar]: [1] })]);
      expect(listIn(server.stored)).toEqual([1]);
    });

    it('is still complete when the server has refused the one before', async () => {
      const { server, one } = two([1]);
      server.refuses = true;
      await expect(one.change({ [sidebar]: [1, 2] })).rejects.toThrow('refused');
      server.refuses = false;
      await one.change({ [sidebar]: [1, 2, 3] });
      expect(listIn(server.stored)).toEqual([1, 2, 3]);
    });
  });

  it('of a page with its own entries is not visible after a refusal, and the next save does not send it', async () => {
    const sidebar = 'saved_views.sidebar_views_visible_ids';
    const server = serverWith({});
    const store = new PreferenceStore({}, true, server);
    server.refuses = true;
    await expect(store.change({ [sidebar]: [1] }, { isEntry: true })).rejects.toThrow('refused');
    expect(readPreference(store.current(), sidebar)).toEqual([]);
    server.refuses = false;
    await store.change({ [sidebar]: [2] }, { isEntry: true });
    expect(readPreference(server.stored, sidebar)).toEqual([2]);
    // Without an answer, the page shows what the server has as soon as it is back.
    server.silence = 'stored';
    await expect(store.change({ [sidebar]: [2, 3] }, { isEntry: true })).rejects.toBe(away);
    expect(readPreference(store.current(), sidebar)).toEqual([2]);
    await vi.waitFor(() => expect(readPreference(store.current(), sidebar)).toEqual([2, 3]));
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

describe('an entry of the settings page', () => {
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
    store.takeBack('theme.color', '#7722aa');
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

  it('that goes back to the former value during a save is a new entry, and is not lost', async () => {
    const server = serverWith({ permissions: { default_view_users: [] } });
    const store = new PreferenceStore(server.stored, true, server);
    store.tryOut({ slim_sidebar: true, 'permissions.default_view_users': [2] });
    const saved = store.saveTried();
    store.takeBack('slim_sidebar', false);
    store.takeBack('permissions.default_view_users', []);
    await saved;
    expect(store.tried()).toEqual({ slim_sidebar: false, 'permissions.default_view_users': [] });
    expect(look(store).slim).toBe(false);
    await store.saveTried();
    expect(server.stored).toEqual({ slim_sidebar: false, permissions: { default_view_users: [] } });
    // The same as what was sent is no entry anymore, also as another list.
    store.tryOut({ 'permissions.default_view_users': [2, 3] });
    const again = store.saveTried();
    store.takeBack('permissions.default_view_users', []);
    store.tryOut({ 'permissions.default_view_users': [3, 2] });
    await again;
    expect(store.tried()).toEqual({});
  });

  it('is saved when the server has it, although no answer came', async () => {
    const server = serverWith({ x_other: 1 });
    const store = new PreferenceStore(server.stored, true, server);
    store.tryOut({ slim_sidebar: true });
    server.silence = 'stored';
    await store.saveTried();
    expect(server.stored).toEqual({ x_other: 1, slim_sidebar: true });
    expect(store.tried()).toEqual({});
    expect(store.current()).toEqual(server.stored);
  });

  it('stays when no answer came and the server does not have it', async () => {
    const server = serverWith({});
    const store = new PreferenceStore({}, true, server);
    store.tryOut({ slim_sidebar: true });
    server.silence = 'lost';
    await expect(store.saveTried()).rejects.toThrow('away');
    expect(store.tried()).toEqual({ slim_sidebar: true });
    store.takeBack();
    expect(look(store).slim).toBe(false);
    expect(store.current()).toEqual(server.stored);
  });

  it('fails at once when nothing was sent', async () => {
    const server = serverWith({});
    let questions = 0;
    server.read = async () => {
      questions += 1;
      throw away;
    };
    const store = new PreferenceStore({}, true, server);
    store.tryOut({ slim_sidebar: true });
    await expect(store.saveTried()).rejects.toThrow('away');
    expect(questions).toBe(1);
    expect(store.tried()).toEqual({ slim_sidebar: true });
  });

  it('is also a change that the server has refused at another place', async () => {
    const server = serverWith({});
    server.refuses = true;
    const store = new PreferenceStore({}, true, server);
    await expect(
      store.change({ slim_sidebar: true, attributes_sections_collapsed: ['attributes'] }),
    ).rejects.toThrow('refused');
    // It is visible, and the page knows that the server does not have it.
    expect(look(store).slim).toBe(true);
    const close = store.openEntries();
    expect(store.tried()).toEqual({ slim_sidebar: true });
    expect(readPreference(store.kept(), 'slim_sidebar')).toBe(false);
    expect(readPreference(store.current(), 'attributes_sections_collapsed')).toEqual(['attributes']);
    // The next one comes while the page is open. A newer entry is not covered.
    store.tryOut({ 'theme.color': '#112233' });
    const refused = store.change({ 'theme.color': '#445566', language: 'de-de' });
    store.tryOut({ 'theme.color': '#778899' });
    await expect(refused).rejects.toThrow('refused');
    expect(store.tried()).toEqual({
      slim_sidebar: true,
      language: 'de-de',
      'theme.color': '#778899',
    });
    server.refuses = false;
    await store.saveTried();
    expect(server.stored).toEqual({
      slim_sidebar: true,
      language: 'de-de',
      theme: { color: '#778899' },
    });
    store.tryOut({ slim_sidebar: false });
    close();
    expect(store.tried()).toEqual({});
    expect(look(store).slim).toBe(true);
  });

  it('in a list changes only what the user has chosen, also when another device was faster', async () => {
    const hidden = 'sidebar.hidden_items';
    const listIn = (json: Json) => readPreference(json, hidden);
    const server = serverWith({});
    const store = new PreferenceStore({}, true, server);
    const end = store.openEntries();
    store.tryOut({ [hidden]: ['mail'] });
    server.stored = { sidebar: { hidden_items: ['trash'] } };
    // Another tab of this browser says so, and the page shows both.
    await store.refresh();
    expect(store.tried()).toEqual({ [hidden]: ['mail', 'trash'] });
    server.stored = { sidebar: { hidden_items: ['trash', 'workflows'] } };
    server.silence = 'stored';
    await store.saveTried();
    expect(listIn(server.stored).toSorted()).toEqual(['mail', 'trash', 'workflows']);
    expect(store.tried()).toEqual({});
    end();
    expect(listIn(store.current()).toSorted()).toEqual(['mail', 'trash', 'workflows']);
  });

  it('in a list that the user takes back during the save is not lost', async () => {
    const hidden = 'sidebar.hidden_items';
    const server = serverWith({});
    const store = new PreferenceStore({}, true, server);
    store.openEntries();
    store.tryOut({ [hidden]: ['mail'] });
    const saved = store.saveTried();
    store.takeBack(hidden, []);
    await saved;
    expect(readPreference(server.stored, hidden)).toEqual(['mail']);
    expect(store.tried()).toEqual({ [hidden]: [] });
    await store.saveTried();
    expect(readPreference(server.stored, hidden)).toEqual([]);
  });

  it('is no entry anymore when another tab has saved the same', async () => {
    const server = serverWith({});
    const [one, other] = [new PreferenceStore({}, true, server), new PreferenceStore({}, true, server)];
    one.tryOut({ slim_sidebar: true, 'permissions.default_owner': null, 'theme.color': '#112233' });
    await other.change({ slim_sidebar: true, 'permissions.default_owner': null });
    await one.refresh();
    expect(one.tried()).toEqual({ 'theme.color': '#112233' });
  });
});

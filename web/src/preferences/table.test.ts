import { describe, expect, it } from 'vitest';
import { type Json, type Preference, readPreference, table, withChanges } from './table.ts';

describe('a stored preference', () => {
  it('has the default when it is missing, null or of another type', () => {
    for (const stored of [
      {},
      { documentListSize: null },
      { documentListSize: 'many' },
      { documentListSize: 7 },
    ])
      expect(readPreference(stored, 'documentListSize')).toBe(50);
    for (const stored of [{}, { dark_mode: null }, { dark_mode: [] }, { dark_mode: { use_system: 'yes' } }])
      expect(readPreference(stored, 'dark_mode.use_system')).toBe(true);
    expect(readPreference({ theme: { color: 'red; x: y' } }, 'theme.color')).toBe('');
    expect(readPreference({}, 'update_checking.enabled')).toBeNull();
  });

  it('can be a text where Depaper writes a boolean or a number', () => {
    expect(readPreference({ dark_mode: { enabled: 'true' } }, 'dark_mode.enabled')).toBe(true);
    expect(readPreference({ dark_mode: { thumb_inverted: 'false' } }, 'dark_mode.thumb_inverted')).toBe(
      false,
    );
    expect(readPreference({ documentListSize: '25' }, 'documentListSize')).toBe(25);
    expect(readPreference({ update_checking: { enabled: 'false' } }, 'update_checking.enabled')).toBe(false);
  });

  it('has a color with and without the sign in front, and never a part of one', () => {
    const color = (stored: unknown) => readPreference({ theme: { color: stored } }, 'theme.color');
    expect([color('#7722AA'), color('7722aa')]).toEqual(['#7722aa', '#7722aa']);
    for (const other of ['#72a', '#7722aaff', 'purple', '# 7722aa', 7_722_111]) expect(color(other)).toBe('');
  });

  it('says for the owner of new objects whether there is none or no decision', () => {
    const owner = (permissions: Json) => readPreference({ permissions }, 'permissions.default_owner');
    expect([owner({}), owner({ default_owner: null }), owner({ default_owner: 3 })]).toEqual([
      undefined,
      null,
      3,
    ]);
  });

  it('is a list of known names or of IDs', () => {
    const stored = {
      sidebar: { hidden_items: ['mail', 'something', 4] },
      saved_views: { sidebar_views_visible_ids: [3, '4', null, 1.5, 'x'] },
    };
    expect(readPreference(stored, 'sidebar.hidden_items')).toEqual(['mail']);
    expect(readPreference(stored, 'saved_views.sidebar_views_visible_ids')).toEqual([3, 4]);
  });

  it('finds the size of a list under its English name', () => {
    const sizes = { 'document types': 100, document_types: undefined, tags: 50, 'storage paths': 100 };
    const read = readPreference(
      { object_list_sizes: { ...sizes, storage_paths: 50 } } as Json,
      'object_list_sizes',
    );
    expect(read).toMatchObject({ document_types: 100, tags: 50, storage_paths: 50, correspondents: 25 });
  });

  it('never comes from the inside of an object of JavaScript', () => {
    const stored = JSON.parse('{"__proto__": {"slim_sidebar": true}, "theme": {"constructor": 1}}');
    expect(readPreference(stored, 'slim_sidebar')).toBe(false);
    expect(readPreference({ slim_sidebar: 'constructor' }, 'slim_sidebar')).toBe(false);
    expect(withChanges(stored, {})).toEqual({ theme: {} });
    expect(Object.getPrototypeOf(withChanges(stored, {}))).toBe(Object.prototype);
  });
});

describe('the object to store', () => {
  it('keeps what Depaper does not know', () => {
    const stored = { theme: { color: '#7722aa', x: 1 }, x_other: { a: [1, null] } };
    expect(withChanges(stored, { 'theme.color': '#112233', slim_sidebar: true })).toEqual({
      theme: { color: '#112233', x: 1 },
      x_other: { a: [1, null] },
      slim_sidebar: true,
    });
    expect(stored.theme.color).toBe('#7722aa');
  });

  it('has no value of the server', () => {
    const stored = {
      version: '1',
      app_title: 'x',
      remote_ocr: { mode: 'x' },
      ai_enabled: true,
      ai_chat_enabled: true,
      trash_delay: 30,
      trash_cleanup_enabled: true,
      time_zone: 'Asia/Kolkata',
      update_checking: { enabled: true, backend_setting: 'default' },
      saved_views: {},
    };
    expect(withChanges(stored, {})).toEqual({ update_checking: { enabled: true }, saved_views: {} });
    expect(withChanges({}, {})).toEqual({});
  });

  it('keeps the other sizes of the lists', () => {
    const stored = { object_list_sizes: { 'document types': 100, tags: 50 } };
    expect(withChanges(stored, { object_list_sizes: { tags: 25 } })).toEqual({
      object_list_sizes: { 'document types': 100, tags: 25 },
    });
  });

  it('keeps the names in a list that Depaper does not know', () => {
    const stored = { sidebar: { hidden_items: ['later', 'mail', 'dashboard'] } };
    expect(readPreference(stored, 'sidebar.hidden_items')).toEqual(['dashboard', 'mail']);
    expect(withChanges(stored, { 'sidebar.hidden_items': ['mail'] })).toEqual({
      sidebar: { hidden_items: ['mail', 'later'] },
    });
    expect(withChanges({}, { 'sidebar.hidden_items': ['mail'] })).toEqual({
      sidebar: { hidden_items: ['mail'] },
    });
  });

  it('gives a wrong value its right form', () => {
    expect(withChanges({ dark_mode: 'dark' }, { 'dark_mode.enabled': true })).toEqual({
      dark_mode: { enabled: true },
    });
  });
});

it('every preference has a default that is stored and read again', () => {
  for (const name of Object.keys(table) as Preference[]) {
    const standard = readPreference({}, name);
    const stored = withChanges({}, { [name]: standard });
    expect(readPreference(JSON.parse(JSON.stringify(stored)), name), name).toEqual(standard);
  }
});

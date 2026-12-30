/**
 * The preferences of a user: their names in the stored object, their types and
 * what counts when the user has not chosen anything. Other clients write the
 * same object, so the reading accepts more forms than Depaper writes.
 */

/** Turns a stored value into a value of the right type, or into the default. */
interface Kind<Value> {
  read: (stored: unknown) => Value;
  /** What is stored for a changed value, if the stored one has parts that Depaper does not know. */
  write?: (value: Value, stored: unknown) => unknown;
}

export type Json = Record<string, unknown>;

export function isObject(value: unknown): value is Json {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function kind<Value>(standard: Value, accept: (stored: unknown) => Value | undefined): Kind<Value> {
  return { read: (stored) => accept(stored) ?? standard };
}

/** Other clients store some switches as the texts "true" and "false". */
function toBoolean(stored: unknown): boolean | undefined {
  if (stored === true || stored === 'true') return true;
  return stored === false || stored === 'false' ? false : undefined;
}

const boolean = (standard: boolean) => kind(standard, toBoolean);

/** Null means that the user has not decided. */
const decision = kind<boolean | null>(null, toBoolean);

const text = kind('', (stored) => (typeof stored === 'string' ? stored : undefined));

/** Another client takes a color also without the sign in front, and stores it in this way. */
const color = kind('', (stored) => {
  const digits = typeof stored === 'string' && /^#?([0-9a-f]{6})$/i.exec(stored)?.[1];
  return digits ? `#${digits.toLowerCase()}` : undefined;
});

function toNumber(stored: unknown): number | undefined {
  const number = typeof stored === 'string' && stored.trim() ? Number(stored) : stored;
  return typeof number === 'number' && Number.isFinite(number) ? number : undefined;
}

const number = <const Choice extends number>(standard: Choice, choices: readonly Choice[]) =>
  kind<Choice>(standard, (stored) => choices.find((choice) => choice === toNumber(stored)));

const choice = <const Choice extends string>(standard: Choice, choices: readonly Choice[]) =>
  kind<Choice>(standard, (stored) => choices.find((one) => one === stored));

const list = <const Choice extends string>(choices: readonly Choice[]): Kind<Choice[]> => ({
  ...kind<Choice[]>([], (stored) =>
    Array.isArray(stored) ? choices.filter((one) => stored.includes(one)) : undefined,
  ),
  // Another client can know more names.
  write: (value, stored) => [
    ...value,
    ...(Array.isArray(stored) ? stored.filter((one) => !choices.includes(one)) : []),
  ],
});

const ids = kind<number[]>([], (stored) =>
  Array.isArray(stored)
    ? stored.flatMap((one) => {
        const id = toNumber(one);
        return id !== undefined && Number.isSafeInteger(id) ? [id] : [];
      })
    : undefined,
);

/** Null means that new objects have no owner, and undefined that the user has not decided. */
const owner: Kind<number | null | undefined> = {
  read: (stored) => (stored === null ? null : toNumber(stored)),
};

/** The names of the lists of attributes and share links. */
export const objectLists = [
  'correspondents',
  'document_types',
  'tags',
  'storage_paths',
  'share_links',
  'share_link_bundles',
] as const;
export type ObjectList = (typeof objectLists)[number];

const listSize = number(25, [25, 50, 100]);

/**
 * An older client stored a size under the name of the list in the language of
 * the user. The English form of it, `document types`, is the only one that can
 * be recognized.
 */
const listSizes: Kind<Record<ObjectList, 25 | 50 | 100>> = {
  read: (stored) => {
    const sizes = isObject(stored) ? stored : {};
    return Object.fromEntries(
      objectLists.map((name) => [name, listSize.read(sizes[name] ?? sizes[name.replaceAll('_', ' ')])]),
    ) as Record<ObjectList, 25 | 50 | 100>;
  },
  write: (sizes, stored) => ({ ...(isObject(stored) ? stored : {}), ...sizes }),
};

/** A dot in a name separates nested objects. */
export const table = {
  language: text,
  documentListSize: number(50, [10, 25, 50, 100]),
  slim_sidebar: boolean(false),
  'sidebar.hidden_items': list([
    'dashboard',
    'saved_views',
    'share_links',
    'workflows',
    'ocr_templates',
    'mail',
    'documentation',
    // The reference has no name for its trash in this list. This one is of Depaper.
    'trash',
  ]),
  attributes_sections_collapsed: list(['attributes']),
  'dark_mode.use_system': boolean(true),
  'dark_mode.enabled': boolean(false),
  'dark_mode.thumb_inverted': boolean(true),
  'theme.color': color,
  'date_display.date_locale': text,
  'date_display.date_format': choice('mediumDate', ['shortDate', 'mediumDate', 'longDate']),
  'bulk_edit.confirmation_dialogs': boolean(true),
  'bulk_edit.apply_on_close': boolean(false),
  'document_details.native_pdf_viewer': boolean(false),
  'document_details.pdf_viewer_zoom_setting': choice('page-width', ['page-width', 'page-fit']),
  'document_details.hidden_fields': list([
    'archive_serial_number',
    'correspondent',
    'document_type',
    'storage_path',
    'tags',
  ]),
  'document_editing.remove_inbox_tags': boolean(false),
  'document_editing.overlay_thumbnail': boolean(true),
  'document_editing.auto_suggest': boolean(true),
  'document_editing.suggestion_source': choice('ai', ['ml', 'ai', 'both']),
  'document_editing.default_edit_mode': choice('create', ['create', 'update']),
  notes_enabled: boolean(true),
  'tags.show_hierarchy': boolean(true),
  'search.db_only': boolean(false),
  'search.more_link': choice('title-content', ['title-content', 'advanced']),
  'notifications.consumer_success': boolean(true),
  'notifications.consumer_failed': boolean(true),
  'saved_views.warn_on_unsaved_change': boolean(true),
  'saved_views.sidebar_views_show_count': boolean(true),
  'saved_views.dashboard_views_visible_ids': ids,
  'saved_views.sidebar_views_visible_ids': ids,
  'saved_views.dashboard_views_sort_order': ids,
  'saved_views.sidebar_views_sort_order': ids,
  'permissions.default_owner': owner,
  'permissions.default_view_users': ids,
  'permissions.default_edit_users': ids,
  'permissions.default_view_groups': ids,
  'permissions.default_edit_groups': ids,
  object_list_sizes: listSizes,
  'update_checking.enabled': decision,
  'whats_new.last_seen_version': text,
  tour_complete: boolean(false),
  // The reference does not have these. Their names must not collide with a later one of it.
  'depaper.single_keys': boolean(true),
};

export type Preference = keyof typeof table;

/** What a user sees at once on the settings page, before it is saved. All others count after the save. */
export const visibleAtOnce: readonly Preference[] = [
  'language',
  'date_display.date_locale',
  'date_display.date_format',
  'dark_mode.use_system',
  'dark_mode.enabled',
  'theme.color',
  'slim_sidebar',
  'sidebar.hidden_items',
];

/** These change while the user does something else. The settings page has no field for them. */
export const onTheSide: readonly Preference[] = [
  'attributes_sections_collapsed',
  'saved_views.dashboard_views_visible_ids',
  'saved_views.sidebar_views_visible_ids',
  'saved_views.dashboard_views_sort_order',
  'saved_views.sidebar_views_sort_order',
  'object_list_sizes',
  'whats_new.last_seen_version',
  'tour_complete',
];

export type PreferenceValue<Name extends Preference> = ReturnType<(typeof table)[Name]['read']>;
/** The sizes of the lists have a key for each list, so a change names only the lists that it means. */
export type PreferenceChanges = {
  [Name in Preference]?: Name extends 'object_list_sizes'
    ? Partial<PreferenceValue<Name>>
    : PreferenceValue<Name>;
};

/**
 * Values that the server puts into the same object. They are no preferences.
 * An old object can contain copies of them.
 */
const serverValues = [
  'version',
  'depaper_version',
  'app_title',
  'app_logo',
  'trash_delay',
  'trash_cleanup_enabled',
  'time_zone',
  'auditlog_enabled',
  'email_enabled',
  'workflow_parts',
  'ai_enabled',
  'ai_chat_enabled',
  'remote_ocr',
  'gmail_oauth_url',
  'outlook_oauth_url',
  'update_checking.backend_setting',
];

/** These names lead to the inside of the objects of JavaScript. */
const dangerous = new Set(['__proto__', 'prototype', 'constructor']);

/** Copies a stored value without the dangerous names, so that it can be read and changed. */
function copied(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(copied);
  if (!isObject(value)) return value;
  return Object.fromEntries(
    Object.entries(value).flatMap(([name, inner]) => (dangerous.has(name) ? [] : [[name, copied(inner)]])),
  );
}

function valueAt(stored: Json, name: string): unknown {
  let value: unknown = stored;
  for (const part of name.split('.')) {
    if (!isObject(value) || !Object.hasOwn(value, part)) return undefined;
    value = value[part];
  }
  return value;
}

/** Sets a value, or removes it if it is undefined. It creates the objects on the way. */
function setValue(stored: Json, name: string, value: unknown): void {
  const parts = name.split('.');
  const last = parts.pop() ?? name;
  let place = stored;
  for (const part of parts) {
    if (!isObject(place[part])) {
      if (value === undefined) return;
      place[part] = {};
    }
    place = place[part] as Json;
  }
  if (value === undefined) delete place[last];
  else place[last] = value;
}

/** What is left of an older change after a newer one. */
export function without(older: PreferenceChanges, newer: PreferenceChanges): PreferenceChanges {
  const minus = (object: object, other: object) =>
    Object.fromEntries(Object.entries(object).filter(([name]) => !Object.hasOwn(other, name)));
  const { object_list_sizes: sizes, ...others } = older;
  // One change can name some of the lists, and the next one others.
  return {
    ...minus(others, newer),
    ...(sizes && { object_list_sizes: minus(sizes, newer.object_list_sizes ?? {}) }),
  };
}

export function readPreference<Name extends Preference>(stored: Json, name: Name): PreferenceValue<Name> {
  return table[name].read(valueAt(stored, name)) as PreferenceValue<Name>;
}

/** Two values of one preference. The order of a list has no meaning for a user who chooses entries of it. */
export function isSame(one: unknown, other: unknown): boolean {
  if (!Array.isArray(one) || !Array.isArray(other)) return one === other;
  return one.length === other.length && one.every((entry) => other.includes(entry));
}

/** Whether the object has this value. A missing one is no value, also if it counts as the same. */
export const hasValue = <Name extends Preference>(
  stored: Json,
  name: Name,
  value: PreferenceValue<Name>,
): boolean => valueAt(stored, name) !== undefined && isSame(readPreference(stored, name), value);

/** What the page knew when the user made a change: the object of the server, and the one that it showed. */
export interface Base {
  stored: Json;
  seen: Json;
}

/**
 * The same changes for an object that is newer than the one that the user saw. A list is stored as a whole, but the
 * user has put in or taken out only some entries. What another device has put in since stays, and what it has taken
 * out does not come back. The order is the one of the user.
 */
export function forNewest(
  changes: PreferenceChanges,
  baseOf: (name: Preference) => Base,
  newest: Json,
): PreferenceChanges {
  const merged = Object.entries(changes).map(([key, value]) => {
    const name = key as Preference;
    if (!Array.isArray(value)) return [name, value];
    const { stored, seen } = baseOf(name);
    const [before, shown, now] = [stored, seen, newest].map(
      (json) => new Set(readPreference(json, name) as readonly unknown[]),
    ) as [Set<unknown>, Set<unknown>, Set<unknown>];
    const own = value.filter((entry) => now.has(entry) || !before.has(entry));
    const others = [...now].filter(
      (entry) => !(value as unknown[]).includes(entry) && !before.has(entry) && !shown.has(entry),
    );
    return [name, [...own, ...others]];
  });
  return Object.fromEntries(merged);
}

/**
 * The complete object to store: what was read, with the changes, and without
 * the values of the server. Names that Depaper does not know stay.
 */
export function withChanges(stored: Json, changes: PreferenceChanges): Json {
  const next = copied(stored) as Json;
  for (const name of serverValues) setValue(next, name, undefined);
  for (const [name, value] of Object.entries(changes)) {
    const { write } = table[name as Preference] as Kind<unknown>;
    setValue(next, name, write ? write(value, valueAt(next, name)) : value);
  }
  return next;
}

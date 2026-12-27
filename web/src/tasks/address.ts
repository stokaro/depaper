/** What the page of the tasks shows, as it stands in the address. */

/** The three groups, in the order of the page. The names are the ones of the counts in the API. */
export const groups = ['needs_attention', 'in_progress', 'completed'] as const;
export type Group = (typeof groups)[number];

export const statusOf = {
  needs_attention: ['failure', 'revoked'],
  in_progress: ['pending', 'started'],
  completed: ['success'],
} as const satisfies Record<Group, readonly string[]>;

/** Where the page looks for the text. */
export const searchPlaces = ['name', 'result', 'id'] as const;
export type SearchPlace = (typeof searchPlaces)[number];

export interface TaskFilters {
  type: string | undefined;
  source: string | undefined;
  text: string;
  place: SearchPlace;
}

/** The address with the number that the API gives for an upload, for example in a link of another program. */
const taskNumber = 'task_id';
const own = {
  group: 'show',
  type: 'type',
  source: 'source',
  text: 'text',
  place: 'in',
  page: 'page',
} as const;

export const groupFrom = (address: URLSearchParams): Group | undefined =>
  groups.find((group) => group === address.get(own.group));

export function filtersFrom(address: URLSearchParams): TaskFilters {
  const id = address.get(taskNumber)?.trim();
  if (id) return { type: undefined, source: undefined, text: id, place: 'id' };
  return {
    type: address.get(own.type) || undefined,
    source: address.get(own.source) || undefined,
    text: address.get(own.text)?.trim() ?? '',
    place: searchPlaces.find((place) => place === address.get(own.place)) ?? 'name',
  };
}

export const countOfFilters = ({ type, source, text }: TaskFilters): number =>
  [type, source, text].filter(Boolean).length;

export const hasFilters = (filters: TaskFilters): boolean => countOfFilters(filters) > 0;

/** The parameter goes away, and the filter stays. Nothing for an address without it. */
export function withoutTaskNumber(address: URLSearchParams): URLSearchParams | undefined {
  if (!address.has(taskNumber)) return undefined;
  const { text, place } = filtersFrom(address);
  return text ? new URLSearchParams({ [own.place]: place, [own.text]: text }) : new URLSearchParams();
}

/** Another group begins with its first page. The filters stay. */
export function withGroup(address: URLSearchParams, group: Group | undefined): URLSearchParams {
  const next = new URLSearchParams(address);
  for (const name of [own.group, own.page]) next.delete(name);
  if (group) next.set(own.group, group);
  return next;
}

export function withFilters(address: URLSearchParams, changes: Partial<TaskFilters>): URLSearchParams {
  const { type, source, text, place } = { ...filtersFrom(address), ...changes };
  const next = new URLSearchParams(address);
  for (const name of [own.type, own.source, own.text, own.place, own.page]) next.delete(name);
  if (type) next.set(own.type, type);
  if (source) next.set(own.source, source);
  if (place !== 'name') next.set(own.place, place);
  if (text.trim()) next.set(own.text, text.trim());
  return next;
}

/** The parameters of the API, without the status. */
export interface TaskParameters {
  acknowledged?: false;
  task_type?: string;
  trigger_source?: string;
  name?: string;
  result?: string;
  task_id?: string;
}

/** Entries that somebody has dismissed are hidden. Only the search for one number finds them too. */
export function parametersOf({ type, source, text, place }: TaskFilters): TaskParameters {
  return {
    ...(!(text && place === 'id') && { acknowledged: false }),
    ...(type && { task_type: type }),
    ...(source && { trigger_source: source }),
    ...(text && { [place === 'id' ? 'task_id' : place]: text }),
  };
}

/**
 * The definition of a custom field as the fields of a form (#166). Each choice of a selection is one field of its
 * own. The server stores the choices as one list, and the documents lose the value of a choice that is missing in
 * it. So a save must change only the choices that the user has changed.
 */

import type { CustomField } from '../api/client.ts';
import { conflicts, type Draft, edit, keepOwn, leaveOut, refresh, shown } from '../documents/draft.ts';

type Settings = NonNullable<CustomField['extra_data']>;
export type StoredChoice = NonNullable<Settings['select_options']>[number];
/** The server gives an ID to a choice without one. */
export type SentChoice = Omit<StoredChoice, 'id'> & { id: string | null };

/** A stored choice has the ID of the server in its name, and a new one a number of this form. */
export type ChoiceKey = `choice:${string}` | `new:${number}`;

/** A choice is undefined when it goes away. */
export type Definition = { name: string; currency: string } & { [key: ChoiceKey]: string | undefined };

export const keyOf = (id: string): ChoiceKey => `choice:${id}`;
/** The ID on the server, or nothing for a new choice. */
export const idOf = (key: ChoiceKey): string | undefined =>
  key.startsWith('choice:') ? key.slice('choice:'.length) : undefined;
export const newKey = (number: number): ChoiceKey => `new:${number}`;
export const isNew = (key: ChoiceKey): boolean => key.startsWith('new:');
const isChoice = (name: string): name is ChoiceKey => /^(?:choice|new):/.test(name);

export const choicesOf = (field: Pick<CustomField, 'extra_data'>): readonly StoredChoice[] =>
  field.extra_data?.select_options ?? [];

export function definitionOf(field: Pick<CustomField, 'name' | 'extra_data'>): Definition {
  const choices = choicesOf(field).map(({ id, label }) => [keyOf(id), label] as const);
  return {
    ...Object.fromEntries(choices),
    name: field.name,
    currency: field.extra_data?.default_currency ?? '',
  };
}

/**
 * The choices in their order: the one of the user, or the one of the server. `order` can miss a choice that
 * somebody else has added. It comes behind the others.
 */
export function shownChoices(
  { stored, edits }: Draft<Definition>,
  field: Pick<CustomField, 'extra_data'> | undefined,
  order: readonly ChoiceKey[] | undefined,
): { key: ChoiceKey; label: string }[] {
  const all = shown({ stored, edits, bases: {} });
  const known = field ? choicesOf(field).map(({ id }) => keyOf(id)) : [];
  const keys = new Set([...(order ?? []), ...known, ...Object.keys(all).filter(isChoice)]);
  return [...keys].flatMap((key) => {
    const { [key]: label } = all;
    return label === undefined ? [] : [{ key, label }];
  });
}

export type ChoiceProblem = 'empty' | 'double';

/**
 * What is wrong with the choices, before anything is sent. Only the ones that the user has touched count: the
 * server allows the same name twice, and an old one must not get in the way of another change. A new choice without
 * a text is no choice yet, and no problem either.
 */
export function problemsOf(
  { edits }: Draft<Definition>,
  choices: readonly { key: ChoiceKey; label: string }[],
): ReadonlyMap<ChoiceKey, ChoiceProblem> {
  const times = new Map<string, number>();
  for (const { label } of choices) times.set(label.trim(), (times.get(label.trim()) ?? 0) + 1);
  return new Map(
    choices.flatMap(({ key, label }): [ChoiceKey, ChoiceProblem][] => {
      if (!(key in edits)) return [];
      if (!label.trim()) return isNew(key) ? [] : [[key, 'empty']];
      return (times.get(label.trim()) ?? 0) > 1 ? [[key, 'double']] : [];
    }),
  );
}

/**
 * The complete list for the server. It begins with the newest one, and changes only what the user has changed. So a
 * choice stays that somebody else has added in the meantime, and so does everything that Depaper does not know.
 */
export function choicesToSend(
  newest: readonly StoredChoice[],
  { edits }: Draft<Definition>,
  order: readonly ChoiceKey[] | undefined,
): SentChoice[] {
  const kept = newest.flatMap((choice): { key: ChoiceKey; choice: SentChoice }[] => {
    const key = keyOf(choice.id);
    if (!(key in edits)) return [{ key, choice }];
    const label = edits[key]?.trim();
    return label === undefined ? [] : [{ key, choice: { ...choice, label } }];
  });
  const added = Object.keys(edits).flatMap((name): typeof kept => {
    const label = isChoice(name) && isNew(name) ? edits[name]?.trim() : undefined;
    return label ? [{ key: name as ChoiceKey, choice: { id: null, label } }] : [];
  });
  const all = [...kept, ...added];
  if (!order) return all.map(({ choice }) => choice);
  const placeOf = ({ key }: { key: ChoiceKey }) => {
    const place = order.indexOf(key);
    return place < 0 ? order.length : place;
  };
  return all.sort((one, other) => placeOf(one) - placeOf(other)).map(({ choice }) => choice);
}

/** Whether the user has changed a choice or the order. Otherwise no list goes to the server. */
export const hasNewChoices = (
  { edits }: Draft<Definition>,
  order: readonly ChoiceKey[] | undefined,
): boolean =>
  order !== undefined ||
  Object.entries(edits).some(([name, label]) => isChoice(name) && !(isNew(name) && !String(label).trim()));

/** The order of the user, or nothing if the server has it already. */
export function orderBeside(
  field: Pick<CustomField, 'extra_data'> | undefined,
  order: readonly ChoiceKey[],
): readonly ChoiceKey[] | undefined {
  const stored = field ? choicesOf(field).map(({ id }) => keyOf(id)) : [];
  const own = order.filter((key) => !isNew(key));
  const isLast = order.slice(own.length).every(isNew);
  const present = stored.filter((key) => own.includes(key));
  return isLast && own.join('\n') === present.join('\n') ? undefined : order;
}

/** What the user has to decide, because somebody else has changed the same. */
export type Question =
  /** The other one has given this name too. Without an own one, the user wants to remove the choice. */
  | { key: keyof Definition; kind: 'renamed'; before: string; own: string | undefined; other: string }
  /** The other one has removed the choice, and the documents have lost its value. */
  | { key: ChoiceKey; kind: 'removed' };

export const questionsOf = (draft: Draft<Definition>): Question[] =>
  conflicts(draft).map((name): Question => {
    const { [name]: other } = draft.stored;
    if (other === undefined) return { key: name as ChoiceKey, kind: 'removed' };
    const { [name]: before = '' } = draft.bases;
    const { [name]: own } = draft.edits;
    return { key: name, kind: 'renamed', before, own, other };
  });

/**
 * Answers a question. Who wants to keep a choice that is gone gets a new one with this name: the ID of the old one
 * means nothing any more. `next` is the key for it.
 */
export function answered(
  draft: Draft<Definition>,
  { key, kind }: Question,
  keepsOwn: boolean,
  next: ChoiceKey,
): Draft<Definition> {
  if (!keepsOwn) return leaveOut(draft, [key]);
  if (kind === 'renamed') return keepOwn(draft, key, draft.stored[key]);
  const { [key]: label } = draft.edits;
  return edit(leaveOut(draft, [key]), next, label);
}

/** The IDs of the choices that the user takes away. The server refuses a list where another one is missing. */
export const removedChoices = ({ edits }: Draft<Definition>): string[] =>
  Object.entries(edits).flatMap(([name, label]) =>
    label === undefined && isChoice(name) && !isNew(name) ? [name.slice('choice:'.length)] : [],
  );

/** A change as it goes to the server. What is missing stays as it is. */
export interface SentChange {
  name?: string;
  extra_data?: Record<string, unknown>;
  removed_options?: string[];
}

/** The body of a request, with nothing that the user has not touched. `now` is the newest state of the field. */
export function changeFor(
  draft: Draft<Definition>,
  order: readonly ChoiceKey[] | undefined,
  now: Pick<CustomField, 'data_type' | 'extra_data'>,
): SentChange {
  const { name, currency } = draft.edits;
  const settings = {
    ...(now.data_type === 'select' &&
      hasNewChoices(draft, order) && { select_options: choicesToSend(choicesOf(now), draft, order) }),
    ...(now.data_type === 'monetary' &&
      currency !== undefined && { default_currency: currency.trim() || null }),
  };
  return {
    ...(name !== undefined && { name: name.trim() }),
    ...(Object.keys(settings).length && { extra_data: { ...now.extra_data, ...settings } }),
    ...('select_options' in settings && { removed_options: removedChoices(draft) }),
  };
}

/** What the user has entered. Without an own order, the one of the server counts. */
export interface Entries {
  draft: Draft<Definition>;
  order: readonly ChoiceKey[] | undefined;
}

/** The entries of a save to which no answer came, and the choices that the field had before it. */
export interface Lost {
  edits: Partial<Definition>;
  before: readonly StoredChoice[];
}

/**
 * Goes on from a newer state of the field. After a save without an answer, some entries can be on the server. They
 * are no changes any more, and what the user has entered since then stays one. A new choice has got its ID there,
 * so it changes its key here. The server does not say which one it was, but its name does.
 */
export function refreshEntries(
  { draft, order }: Entries,
  now: Pick<CustomField, 'name' | 'extra_data'>,
  lost?: Lost,
): Entries {
  const answer = definitionOf(now);
  if (!lost) return { draft: refresh(draft, answer), order };
  const old = new Set(lost.before.map(({ id }) => id));
  const added = choicesOf(now).filter(({ id }) => !old.has(id));
  const arrived: Partial<Definition> = {};
  const keys = new Map<ChoiceKey, ChoiceKey>();
  for (const [name, value] of Object.entries(lost.edits) as [keyof Definition, string | undefined][]) {
    if (!isChoice(name) || !isNew(name)) {
      if (answer[name] === value?.trim()) Object.assign(arrived, { [name]: value });
      continue;
    }
    const place = added.findIndex(({ label }) => label === value?.trim());
    if (place < 0) continue;
    const [{ id } = { id: '' }] = added.splice(place, 1);
    keys.set(name, keyOf(id));
    Object.assign(arrived, { [keyOf(id)]: value });
  }
  const edits = Object.entries(draft.edits).flatMap(([name, value]) => {
    const key = keys.get(name as ChoiceKey);
    // A new choice without a text is none. Here it means that the user does not want it any more.
    return key ? (value?.trim() ? [[key, value]] : []) : [[name, value]];
  });
  const next = refresh({ ...draft, edits: Object.fromEntries(edits) }, answer, arrived);
  const all = shown(next);
  const own = order?.map((key) => keys.get(key) ?? key).filter((key) => all[key] !== undefined);
  return { draft: next, order: own && orderBeside(now, own) };
}

/** The filters of the document list for a field, also where it is empty, and for one choice of it. */
export const withField = (id: number): string => JSON.stringify(['OR', [[id, 'exists', true]]]);
export const withChoice = (id: number, choice: string): string =>
  JSON.stringify(['AND', [[id, 'exact', choice]]]);

/** So many choices stand on one page of the dialog. */
export const onOnePage = 8;

export const pageOf = (index: number): number => Math.floor(index / onOnePage) + 1;
export const pagesFor = (count: number): number => Math.max(Math.ceil(count / onOnePage), 1);

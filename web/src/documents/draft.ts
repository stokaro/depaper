import { RequestError } from '../api/failure.ts';

/**
 * The state of a form over a stored object. It keeps only the fields that
 * differ from the stored object, so a request changes nothing else.
 */
export interface Draft<Fields extends object> {
  /** What the server had at the last answer. */
  stored: Fields;
  /** A field that some objects do not have can be undefined here. The user then takes it away. */
  edits: Partial<Fields>;
  /** What the server had when the user began to change each field. */
  bases: Partial<Fields>;
}

export const newDraft = <Fields extends object>(stored: Fields): Draft<Fields> => ({
  stored,
  edits: {},
  bases: {},
});

const isPlainObject = (value: unknown): value is object =>
  typeof value === 'object' && value !== null && Object.getPrototypeOf(value) === Object.prototype;

function same(left: unknown, right: unknown): boolean {
  // A value with parts, for example the actions of a workflow in their order. Each answer has another object.
  if (isPlainObject(left) && isPlainObject(right)) return JSON.stringify(left) === JSON.stringify(right);
  if (Array.isArray(left) && Array.isArray(right)) {
    return left.length === right.length && left.every((item) => right.includes(item));
  }
  const isEmpty = (value: unknown) => value === null || (Array.isArray(value) && value.length === 0);
  return left === right || (isEmpty(left) && isEmpty(right));
}

/**
 * The values as lists, if the entries of all of them can be merged. Null is an empty list. A field that is
 * missing is no list: whether it goes away or gets another entry is a question for the user.
 */
function lists(name: PropertyKey, base: unknown, own: unknown, stored: unknown): unknown[] | undefined {
  const values = [base, own, stored];
  const isList = (value: unknown) => value === null || Array.isArray(value);
  if (!values.every(isList) || !values.some(Array.isArray)) return undefined;
  const result = merged(values[0] ?? [], values[1] ?? [], values[2] ?? []);
  // No columns means the usual fields. Ask before a concurrent change replaces that choice,
  // or two removals together would bring back all the usual columns.
  if (name === 'display_fields' && [...values, result].some((value) => !value?.length)) return undefined;
  return result;
}

const names = <Fields extends object>(fields: Partial<Fields>) => Object.keys(fields) as (keyof Fields)[];

export function shown<Fields extends object>({ stored, edits }: Draft<Fields>): Fields {
  return { ...stored, ...edits };
}

export const isChanged = <Fields extends object>({ edits }: Draft<Fields>): boolean =>
  names(edits).length > 0;

function without<Fields extends object>(fields: Partial<Fields>, name: keyof Fields): Partial<Fields> {
  const { [name]: _gone, ...others } = fields;
  return others as Partial<Fields>;
}

/** Changes one field. A field that gets its stored value back counts as unchanged. */
export function edit<Fields extends object, Name extends keyof Fields>(
  { stored, edits, bases }: Draft<Fields>,
  name: Name,
  value: Fields[Name],
): Draft<Fields> {
  if (same(value, stored[name])) {
    return { stored, edits: without(edits, name), bases: without(bases, name) };
  }
  const base = name in bases ? (bases[name] as Fields[Name]) : stored[name];
  return { stored, edits: { ...edits, [name]: value }, bases: { ...bases, [name]: base } };
}

/**
 * The fields that somebody else has saved while the user was changing them.
 * Ordinary lists have no conflict, because their entries are merged.
 */
export function conflicts<Fields extends object>({ stored, edits, bases }: Draft<Fields>): (keyof Fields)[] {
  return names(edits).filter(
    (name) => !same(stored[name], bases[name]) && !lists(name, bases[name], edits[name], stored[name]),
  );
}

/**
 * The user stays with the own value although somebody else has saved `seen`. A value that came after this
 * one is still a conflict.
 */
export const keepOwn = <Fields extends object, Name extends keyof Fields>(
  draft: Draft<Fields>,
  name: Name,
  seen: Fields[Name],
): Draft<Fields> => ({ ...draft, bases: { ...draft.bases, [name]: seen } });

/** Puts what the user has added and removed into a list that somebody else has changed. */
function merged(base: unknown[], own: unknown[], stored: unknown[]): unknown[] {
  const added = own.filter((item) => !base.includes(item) && !stored.includes(item));
  return [...stored.filter((item) => own.includes(item) || !base.includes(item)), ...added];
}

/**
 * Takes over a newer answer of the server. It can be the answer to a request
 * that sent `sent`. What the user has changed since then stays as a change.
 */
export function refresh<Fields extends object>(
  draft: Draft<Fields>,
  answer: Fields,
  sent: Partial<Fields> = {},
): Draft<Fields> {
  const now = shown(draft);
  let next = newDraft(answer);
  for (const name of new Set([...names(sent), ...names(draft.edits)])) {
    const isSent = name in sent;
    if (isSent && same(now[name], sent[name])) continue;
    const base = (isSent ? sent[name] : draft.bases[name]) as Fields[keyof Fields];
    const [own, stored] = [now[name], answer[name]];
    const all = lists(name, base, own, stored);
    if (all) {
      next = edit(next, name, all as Fields[keyof Fields]);
      continue;
    }
    // Two people have added the same field, and this user has not typed a value yet.
    if (base === undefined && own === null && stored !== undefined) continue;
    next = edit(next, name, own);
    // The answer to the own request is no surprise. Everything else is a conflict.
    if (!isSent && name in next.edits) next = { ...next, bases: { ...next.bases, [name]: base } };
  }
  return next;
}

/** The draft without the changes of these fields. */
export const leaveOut = <Fields extends object>(
  { stored, edits, bases }: Draft<Fields>,
  gone: readonly (keyof Fields)[],
): Draft<Fields> => ({
  stored,
  edits: gone.reduce<Partial<Fields>>(without, edits),
  bases: gone.reduce<Partial<Fields>>(without, bases),
});

/** Nobody knows whether the server has these changes, because no answer came to the request. */
export class Unanswered<Fields extends object> extends Error {
  readonly sent: Draft<Fields>;

  constructor(sent: Draft<Fields>) {
    super('The server did not answer to a change');
    this.sent = sent;
  }
}

/** The error of the next try. If the server is still away, nobody knows more than before. */
export const stillUnanswered = <Fields extends object>(error: unknown, lost: Draft<Fields> | undefined) =>
  lost && error instanceof RequestError && error.kind === 'away' ? new Unanswered(lost) : error;

/** Whether the server has all changes of a request to which no answer came. */
export const hasArrived = <Fields extends object>(sent: Draft<Fields>, answer: Fields): boolean =>
  !isChanged(refresh(sent, answer));

/**
 * Takes over a newer state of the server after a request without an answer. If the changes are there, they are
 * the own ones, and not those of somebody else.
 */
export const refreshAfter = <Fields extends object>(
  draft: Draft<Fields>,
  answer: Fields,
  lost: Draft<Fields> | undefined,
): Draft<Fields> => refresh(draft, answer, lost && hasArrived(lost, answer) ? lost.edits : {});

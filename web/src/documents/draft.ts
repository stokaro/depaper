/**
 * The state of a form over a stored object. It keeps only the fields that
 * differ from the stored object, so a request changes nothing else.
 */
export interface Draft<Fields extends object> {
  /** What the server had at the last answer. */
  stored: Fields;
  edits: Partial<Fields>;
  /** What the server had when the user began to change each field. */
  bases: Partial<Fields>;
}

export const newDraft = <Fields extends object>(stored: Fields): Draft<Fields> => ({
  stored,
  edits: {},
  bases: {},
});

function same(left: unknown, right: unknown): boolean {
  if (Array.isArray(left) && Array.isArray(right)) {
    return left.length === right.length && left.every((item) => right.includes(item));
  }
  return left === right;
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
 * A list has no conflict, because its entries are merged.
 */
export function conflicts<Fields extends object>({ stored, edits, bases }: Draft<Fields>): (keyof Fields)[] {
  return names(edits).filter((name) => !Array.isArray(stored[name]) && !same(stored[name], bases[name]));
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
    if (Array.isArray(base) && Array.isArray(own) && Array.isArray(stored)) {
      next = edit(next, name, merged(base, own, stored) as Fields[keyof Fields]);
      continue;
    }
    next = edit(next, name, own);
    // The answer to the own request is no surprise. Everything else is a conflict.
    if (!isSent && name in next.edits) next = { ...next, bases: { ...next.bases, [name]: base } };
  }
  return next;
}

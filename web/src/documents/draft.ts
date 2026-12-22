/**
 * The state of a form over a stored object. It keeps only the fields that
 * differ from the stored object, so a request changes nothing else.
 */
export interface Draft<Fields extends object> {
  stored: Fields;
  edits: Partial<Fields>;
}

function same(left: unknown, right: unknown): boolean {
  if (Array.isArray(left) && Array.isArray(right)) {
    return left.length === right.length && left.every((item) => right.includes(item));
  }
  return left === right;
}

export function shown<Fields extends object>({ stored, edits }: Draft<Fields>): Fields {
  return { ...stored, ...edits };
}

/** Changes one field. A field that gets its stored value back counts as unchanged. */
export function edit<Fields extends object, Name extends keyof Fields>(
  draft: Draft<Fields>,
  name: Name,
  value: Fields[Name],
): Draft<Fields> {
  const { [name]: _previous, ...others } = draft.edits;
  if (same(value, draft.stored[name])) return { ...draft, edits: others as Partial<Fields> };
  return { ...draft, edits: { ...draft.edits, [name]: value } };
}

/**
 * Takes over the answer to a request that sent `sent`. What the user changed
 * while the request was running stays as a new change.
 */
export function afterSave<Fields extends object>(
  draft: Draft<Fields>,
  sent: Partial<Fields>,
  answer: Fields,
): Draft<Fields> {
  const now = shown(draft);
  let next: Draft<Fields> = { stored: answer, edits: {} };
  for (const name of new Set([...Object.keys(sent), ...Object.keys(draft.edits)]) as Set<keyof Fields>) {
    if (!(name in sent) || !same(now[name], sent[name])) next = edit(next, name, now[name]);
  }
  return next;
}

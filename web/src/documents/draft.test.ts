import { describe, expect, it } from 'vitest';
import { afterSave, type Draft, edit, shown } from './draft.ts';

interface Fields {
  title: string;
  serial: number | null;
  tags: number[];
}

const stored: Fields = { title: 'Rental agreement', serial: null, tags: [1, 2] };
const fresh: Draft<Fields> = { stored, edits: {} };

describe('a draft', () => {
  it('contains only the fields that were changed', () => {
    const draft = edit(fresh, 'title', 'Rental agreement 2026');
    expect(draft.edits).toEqual({ title: 'Rental agreement 2026' });
    expect(shown(draft)).toEqual({ ...stored, title: 'Rental agreement 2026' });
  });

  it('is unchanged again when a field gets its stored value back', () => {
    const draft = edit(edit(fresh, 'title', 'x'), 'title', stored.title);
    expect(draft.edits).toEqual({});
  });

  it('does not count another order of the tags as a change', () => {
    expect(edit(fresh, 'tags', [2, 1]).edits).toEqual({});
    expect(edit(fresh, 'tags', [2]).edits).toEqual({ tags: [2] });
  });
});

describe('after a save', () => {
  it('shows the value of the server, which can differ from the sent one', () => {
    const draft = edit(fresh, 'title', 'New');
    const next = afterSave(draft, draft.edits, { ...stored, title: 'New (trimmed)' });
    expect(next).toEqual({ stored: { ...stored, title: 'New (trimmed)' }, edits: {} });
  });

  it('keeps another field that was changed while the request was running', () => {
    const sent = edit(fresh, 'title', 'New').edits;
    const draft = edit(edit(fresh, 'title', 'New'), 'serial', 42);
    expect(afterSave(draft, sent, { ...stored, title: 'New' }).edits).toEqual({ serial: 42 });
  });

  it('keeps a second change of the same field', () => {
    const sent = edit(fresh, 'title', 'New').edits;
    const draft = edit(fresh, 'title', 'Newer');
    expect(afterSave(draft, sent, { ...stored, title: 'New' }).edits).toEqual({ title: 'Newer' });
  });

  it('keeps the old value as a change when the user took the sent change back', () => {
    const sent = edit(fresh, 'title', 'New').edits;
    expect(afterSave(fresh, sent, { ...stored, title: 'New' }).edits).toEqual({ title: stored.title });
  });

  it('takes over what somebody else changed in the meantime', () => {
    const sent = edit(fresh, 'title', 'New').edits;
    const next = afterSave(edit(fresh, 'title', 'New'), sent, { title: 'New', serial: 7, tags: [3] });
    expect(shown(next)).toEqual({ title: 'New', serial: 7, tags: [3] });
  });
});

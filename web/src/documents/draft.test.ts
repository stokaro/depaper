import { describe, expect, it } from 'vitest';
import { conflicts, edit, isChanged, keepOwn, newDraft, refresh, shown } from './draft.ts';

interface Fields {
  title: string;
  serial: number | null;
  tags: number[];
}

const stored: Fields = { title: 'Rental agreement', serial: null, tags: [1, 2] };
const fresh = newDraft(stored);

describe('a draft', () => {
  it('contains only the fields that were changed', () => {
    const draft = edit(fresh, 'title', 'Rental agreement 2026');
    expect(draft.edits).toEqual({ title: 'Rental agreement 2026' });
    expect(shown(draft)).toEqual({ ...stored, title: 'Rental agreement 2026' });
  });

  it('is unchanged again when a field gets its stored value back', () => {
    const draft = edit(edit(fresh, 'title', 'x'), 'title', stored.title);
    expect(isChanged(draft)).toBe(false);
    expect(draft).toEqual(fresh);
  });

  it('does not count another order of the tags as a change', () => {
    expect(edit(fresh, 'tags', [2, 1]).edits).toEqual({});
    expect(edit(fresh, 'tags', [2]).edits).toEqual({ tags: [2] });
  });
});

describe('after a save', () => {
  it('shows the value of the server, which can differ from the sent one', () => {
    const draft = edit(fresh, 'title', 'New');
    const answer = { ...stored, title: 'New (trimmed)' };
    expect(refresh(draft, answer, draft.edits)).toEqual(newDraft(answer));
  });

  it('keeps another field that was changed while the request was running', () => {
    const sent = edit(fresh, 'title', 'New').edits;
    const draft = edit(edit(fresh, 'title', 'New'), 'serial', 42);
    const next = refresh(draft, { ...stored, title: 'New' }, sent);
    expect(next.edits).toEqual({ serial: 42 });
    expect(conflicts(next)).toEqual([]);
  });

  it('keeps a second change of the same field, and it is no conflict', () => {
    const sent = edit(fresh, 'title', 'New').edits;
    const next = refresh(edit(fresh, 'title', 'Newer'), { ...stored, title: 'New' }, sent);
    expect(next.edits).toEqual({ title: 'Newer' });
    expect(conflicts(next)).toEqual([]);
  });

  it('keeps the old value as a change when the user took the sent change back', () => {
    const sent = edit(fresh, 'title', 'New').edits;
    expect(refresh(fresh, { ...stored, title: 'New' }, sent).edits).toEqual({ title: stored.title });
  });

  it('does not bring a tag back that was removed while the request was running', () => {
    const sent = edit(fresh, 'tags', [1, 2, 3]).edits;
    // The server adds the tag 9 above tag 3.
    const next = refresh(edit(fresh, 'tags', [2, 3]), { ...stored, tags: [1, 2, 3, 9] }, sent);
    expect(next.edits).toEqual({ tags: [2, 3, 9] });
  });
});

describe('a change of somebody else', () => {
  it('appears in the fields that the user did not touch', () => {
    const next = refresh(edit(fresh, 'title', 'New'), { ...stored, serial: 7 });
    expect(shown(next)).toEqual({ ...stored, title: 'New', serial: 7 });
    expect(conflicts(next)).toEqual([]);
  });

  it('is a conflict in a field that the user has changed, until one of the values is chosen', () => {
    const theirs = { ...stored, title: 'Theirs' };
    const next = refresh(edit(fresh, 'title', 'Mine'), theirs);
    expect(shown(next).title).toBe('Mine');
    expect(conflicts(next)).toEqual(['title']);
    expect(conflicts(edit(next, 'title', 'Mine too'))).toEqual(['title']);
    expect(refresh(next, theirs)).toEqual(next);
    expect(edit(next, 'title', 'Theirs')).toEqual(newDraft(theirs));
  });

  it('is decided when the user keeps the own value, until the next one comes', () => {
    const theirs = { ...stored, title: 'Theirs' };
    const kept = keepOwn(refresh(edit(fresh, 'title', 'Mine'), theirs), 'title', 'Theirs');
    expect(conflicts(kept)).toEqual([]);
    expect(kept.edits).toEqual({ title: 'Mine' });
    expect(conflicts(refresh(kept, theirs))).toEqual([]);
    expect(conflicts(edit(kept, 'title', 'Mine too'))).toEqual([]);
    const newest = refresh(kept, { ...stored, title: 'A third one' });
    expect(conflicts(newest)).toEqual(['title']);
    // The decision was about a value that the server no longer has.
    expect(conflicts(keepOwn(newest, 'title', 'Theirs'))).toEqual(['title']);
  });

  it('is no conflict when both have saved the same', () => {
    expect(isChanged(refresh(edit(fresh, 'title', 'Same'), { ...stored, title: 'Same' }))).toBe(false);
  });

  it('is merged with the own tags', () => {
    const own = edit(fresh, 'tags', [2, 5]);
    const next = refresh(own, { ...stored, tags: [1, 2, 8] });
    expect(shown(next).tags).toEqual([2, 8, 5]);
    expect(conflicts(next)).toEqual([]);
    expect(isChanged(refresh(own, { ...stored, tags: [2, 5] }))).toBe(false);
  });
});

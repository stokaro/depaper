import { describe, expect, it } from 'vitest';
import {
  conflicts,
  edit,
  hasArrived,
  isChanged,
  keepOwn,
  leaveOut,
  newDraft,
  refresh,
  refreshAfter,
  shown,
} from './draft.ts';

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

/** A document can have a custom field or not. Without a value, the field is null. */
describe('a field that can be missing', () => {
  interface Custom {
    text?: string | null | undefined;
    links?: number[] | null | undefined;
  }
  const none = newDraft<Custom>({});
  const both = newDraft<Custom>({ text: 'old', links: [1, 2] });

  it('can be added without a value, and taken away again', () => {
    const added = edit(none, 'text', null);
    expect(added.edits).toEqual({ text: null });
    expect(isChanged(edit(added, 'text', undefined))).toBe(false);
  });

  it('can be taken away from the document', () => {
    const draft = edit(both, 'text', undefined);
    expect(isChanged(draft)).toBe(true);
    expect('text' in draft.edits).toBe(true);
    expect(shown(draft).text).toBeUndefined();
    expect(isChanged(edit(draft, 'text', 'old'))).toBe(false);
  });

  it('stays when it was added while the answer was on its way', () => {
    const sent = edit(none, 'links', [3]).edits;
    const next = refresh(edit(edit(none, 'links', [3]), 'text', null), { links: [3] }, sent);
    expect(next.edits).toEqual({ text: null });
  });

  it('is gone after the answer to its removal', () => {
    const draft = edit(both, 'text', undefined);
    expect(isChanged(refresh(draft, { links: [1, 2] }, draft.edits))).toBe(false);
  });

  it('gets the value of somebody else as long as the user has typed none', () => {
    const next = refresh(edit(none, 'text', null), { text: 'theirs' });
    expect(isChanged(next)).toBe(false);
    expect(conflicts(refresh(edit(none, 'text', 'mine'), { text: 'theirs' }))).toEqual(['text']);
  });

  it('is a conflict when one person takes it away and the other one changes it', () => {
    expect(conflicts(refresh(edit(both, 'text', undefined), { text: 'new', links: [1, 2] }))).toEqual([
      'text',
    ]);
    expect(conflicts(refresh(edit(both, 'text', 'mine'), { links: [1, 2] }))).toEqual(['text']);
    expect(conflicts(refresh(edit(both, 'links', undefined), { text: 'old', links: [1, 2, 3] }))).toEqual([
      'links',
    ]);
    expect(conflicts(refresh(edit(both, 'links', [2]), { text: 'old' }))).toEqual(['links']);
  });

  it('merges its links with the ones of somebody else, also when one side is empty', () => {
    const next = refresh(edit(both, 'links', [2, 5]), { text: 'old', links: [1, 2, 8] });
    expect(shown(next).links).toEqual([2, 8, 5]);
    expect(conflicts(next)).toEqual([]);
    expect(shown(refresh(edit(both, 'links', null), { text: 'old', links: [1, 2, 8] })).links).toEqual([8]);
    expect(shown(refresh(edit(both, 'links', [1, 2, 5]), { text: 'old', links: null })).links).toEqual([5]);
  });

  it('has no change between no value and an empty list', () => {
    expect(isChanged(edit(newDraft<Custom>({ links: [] }), 'links', null))).toBe(false);
  });
});

describe('a request without an answer', () => {
  const sent = edit(edit(fresh, 'title', 'mine'), 'tags', [2, 5]);

  it('has arrived when the server has all changes, whatever else is new there', () => {
    expect(hasArrived(sent, { title: 'mine', serial: 7, tags: [2, 5, 9] })).toBe(true);
    expect(hasArrived(sent, stored)).toBe(false);
    expect(hasArrived(sent, { title: 'mine', serial: null, tags: [1, 2] })).toBe(false);
    // The server has put a removed tag back.
    expect(hasArrived(sent, { title: 'mine', serial: null, tags: [1, 2, 5] })).toBe(false);
  });

  it('that has arrived makes no conflict with what the user has typed since', () => {
    const later = edit(edit(sent, 'title', 'mine too'), 'tags', [2, 5, 6]);
    const answer = { title: 'mine', serial: null, tags: [2, 5] };
    const next = refreshAfter(later, answer, sent);
    expect(next.edits).toEqual({ title: 'mine too', tags: [2, 5, 6] });
    expect(conflicts(next)).toEqual([]);
    expect(conflicts(refreshAfter(later, answer, undefined))).toEqual(['title']);
  });

  it('that has not arrived leaves a change of somebody else a conflict', () => {
    const theirs = { title: 'theirs', serial: null, tags: [1, 2] };
    expect(conflicts(refreshAfter(sent, theirs, sent))).toEqual(['title']);
  });
});

it('a draft without some fields still has the others', () => {
  const draft = edit(edit(fresh, 'title', 'mine'), 'serial', 7);
  expect(leaveOut(draft, ['title'])).toEqual(edit(fresh, 'serial', 7));
  expect(isChanged(leaveOut(draft, ['title', 'serial']))).toBe(false);
});

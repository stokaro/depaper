import { describe, expect, it } from 'vitest';
import type { MessageId } from '../../text/catalog.ts';
import { failuresIn, linesOfNotes, listOf, moved, movedBeside, namedIn, notesFrom, turnOf } from './pages.ts';

/** Shows the message and its values, so that a test does not depend on the words. */
const text = (id: MessageId, values: object = {}) => [id, ...Object.values(values)].join(' ');

describe('a turn', () => {
  it.each([
    [0, 0],
    [90, 90],
    [-90, 270],
    [360, 0],
    [-450, 270],
    [540, 180],
  ])('of %i degrees is one of %i for the server', (degrees, turn) => {
    expect(turnOf(degrees)).toBe(turn);
  });
});

describe('the order of the pages', () => {
  it('changes by one place', () => {
    expect(moved([1, 2, 3], 2, 1)).toEqual([1, 3, 2]);
    expect(moved([1, 2, 3], 0, 1)).toEqual([2, 1, 3]);
  });

  it.each([
    [1, 3, 'after', [2, 3, 1]],
    [1, 3, 'before', [2, 1, 3]],
    [3, 1, 'before', [3, 1, 2]],
    [3, 1, 'after', [1, 3, 2]],
    [2, 2, 'after', [1, 2, 3]],
  ] as const)('changes when %i is dropped at %i, %s it', (id, other, side, order) => {
    expect(movedBeside([1, 2, 3], id, other, side)).toEqual(order);
  });
});

describe('the end of an operation', () => {
  const result = {
    left_out: [
      { document_id: 4, reason: 'needs_password' },
      { document_id: 5, reason: 'not_a_pdf' },
      { document_id: 6, reason: 'not_a_pdf' },
    ],
    without_bookmarks: [7],
  };

  it('has one line for each reason', () => {
    const titles = new Map([
      [4, 'Contract'],
      [5, 'Notes'],
      [6, ''],
    ]);
    expect(linesOfNotes(notesFrom(result), titles, text)).toEqual([
      'pages-needs-password Contract',
      'pages-not-a-pdf Notes, untitled 6',
      'pages-without-bookmarks untitled 7',
    ]);
  });

  it('names a few documents of a long list, and the number of the others', () => {
    const left_out = Array.from({ length: 8 }, (_, index) => ({ document_id: index, reason: 'damaged' }));
    const notes = notesFrom({ left_out });
    const titles = new Map(namedIn(notes).map((id) => [id, `D${id}`]));
    expect(titles.size).toBe(5);
    expect(linesOfNotes(notes, titles, text)).toEqual(['pages-damaged names-and-more D0, D1, D2, D3, D4 3']);
  });

  it('names the documents that could not be turned, from the sentence of the server', () => {
    const list = '4 (it needs a password), 15 (the file is damaged), 6 (its file is missing on the server)';
    const failed = [
      { id: 4, reason: 'needs_password' },
      { id: 15, reason: 'damaged' },
      { id: 6, reason: 'file_missing' },
    ];
    const [some, none] = ['Only a part of the documents was changed.', 'Nothing was changed.'];
    const start = 'Depaper could not do this for:';
    expect(failuresIn(`${some} ${start} ${list}.`)).toEqual({ isPart: true, failed, more: 0 });
    expect(failuresIn(`${none} ${start} ${list} and 12 more.`)).toEqual({ isPart: false, failed, more: 12 });
    expect(listOf([4, 15, 6], new Map([[4, 'Contract']]), text, 12)).toBe(
      'names-and-more Contract, untitled 15, untitled 6 12',
    );
  });

  it.each([
    '',
    'The operation was stopped.',
    'Nothing was changed. A document or a version is gone, or your rights have changed.',
    // A new reason of a later server. The user reads the whole sentence then.
    'Nothing was changed. Depaper could not do this for: 4 (it needs a password), 5 (it is too large).',
  ])('finds no documents in the sentence "%s"', (sentence) => {
    expect(failuresIn(sentence)).toBeUndefined();
  });

  it('can have strange values, or none', () => {
    const nothing = { leftOut: [], withoutBookmarks: [] };
    expect(notesFrom(null)).toEqual(nothing);
    expect(notesFrom({ left_out: 'a', without_bookmarks: { a: 1 } })).toEqual(nothing);
    expect(notesFrom({ left_out: [null, { document_id: 'a' }], without_bookmarks: ['a'] })).toEqual(nothing);
  });
});

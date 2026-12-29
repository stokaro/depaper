import { describe, expect, it } from 'vitest';
import type { MessageId } from '../../text/catalog.ts';
import { linesOfNotes, listOf, namedIn, notesFrom, turnOf } from './pages.ts';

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
      // Nobody knows whether this one has a title.
      'pages-without-bookmarks document-number 7',
    ]);
  });

  it('names a few documents of a long list, and the number of the others', () => {
    const left_out = Array.from({ length: 8 }, (_, index) => ({ document_id: index, reason: 'damaged' }));
    const notes = notesFrom({ left_out });
    const titles = new Map(namedIn(notes).map((id) => [id, `D${id}`]));
    expect(titles.size).toBe(5);
    expect(linesOfNotes(notes, titles, text)).toEqual(['pages-damaged names-and-more D0, D1, D2, D3, D4 3']);
  });

  it('names the documents that failed independently of the words of the server', () => {
    const notes = notesFrom({
      error_message: 'Nothing about these numbers.',
      failed: [
        { document_id: 4, reason: 'needs_password' },
        { document_id: 15, reason: 'damaged' },
        { document_id: 6, reason: 'file_missing' },
      ],
    });
    expect(notes.failed).toEqual([
      { id: 4, reason: 'needs_password' },
      { id: 15, reason: 'damaged' },
      { id: 6, reason: 'file_missing' },
    ]);
    expect(listOf([4, 15, 6], new Map([[4, 'Contract']]), text, 12)).toBe(
      'names-and-more Contract, document-number 15, document-number 6 12',
    );
  });

  it('can have strange values, or none', () => {
    const nothing = { failed: [], leftOut: [], withoutBookmarks: [] };
    expect(notesFrom(null)).toEqual(nothing);
    expect(notesFrom({ left_out: 'a', without_bookmarks: { a: 1 } })).toEqual(nothing);
    expect(notesFrom({ left_out: [null, { document_id: 'a' }], without_bookmarks: ['a'] })).toEqual(nothing);
  });
});

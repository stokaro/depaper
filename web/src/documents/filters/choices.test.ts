import { describe, expect, it, vi } from 'vitest';
import {
  clickTag,
  hasMode,
  isReady,
  noTags,
  readOneOf,
  readTags,
  readText,
  toggleOneOf,
  toggleTag,
  wordsToMark,
  writeOneOf,
  writeTags,
  writeText,
} from './choices.ts';

const { parameters } = vi.hoisted(() => ({ parameters: {} as Record<string, string> }));
vi.mock('../../api/parameters.ts', () => ({ documentParameters: parameters }));

describe('the choice of tags', () => {
  it('goes from chosen to excluded and to gone', () => {
    const chosen = toggleTag(noTags, 3);
    expect(writeTags(chosen)).toEqual({ tags__id__all: '3' });
    const excluded = toggleTag(chosen, 3);
    expect(writeTags(excluded)).toEqual({ tags__id__none: '3' });
    expect(writeTags(toggleTag(excluded, 3))).toEqual({});
  });

  it('takes the tags below along when a tag is excluded', () => {
    const both = { ...noTags, chosen: [1, 2, 9] };
    expect(toggleTag(both, 1, [2])).toEqual({ ...noTags, chosen: [9], excluded: [1] });
  });

  it('reads every form of the address back', () => {
    for (const filters of [
      { tags__id__all: '3,4' },
      { tags__id__in: '3,4' },
      { tags__id__in: '3,4', tags__id__none: '5' },
    ] as Record<string, string>[]) {
      const { choice, names } = readTags(filters);
      expect(writeTags(choice)).toEqual(filters);
      expect(names).toEqual(Object.keys(filters));
    }
    expect(writeTags(readTags({ is_tagged: 'false' }).choice)).toEqual({ is_tagged: '0' });
    expect(readTags({ tags__id: '7' }).choice.chosen).toEqual([7]);
  });

  it('leaves a second parameter of the same kind alone', () => {
    expect(readTags({ tags__id__all: '3', tags__id__in: '4', is_tagged: 'true' }).names).toEqual([
      'tags__id__all',
    ]);
  });

  it('has the entry for no tags alone', () => {
    const empty = toggleTag({ ...noTags, chosen: [1], excluded: [2] }, null);
    expect(writeTags(empty)).toEqual({ is_tagged: '0' });
    expect(writeTags(toggleTag(empty, 3))).toEqual({ tags__id__all: '3' });
    expect(writeTags(toggleTag(empty, null))).toEqual({});
  });

  it('adds and removes a tag with clicks in the list', () => {
    const one = clickTag({ ...noTags, excluded: [3] }, 3);
    expect(one).toEqual({ ...noTags, chosen: [3] });
    expect(clickTag(one, 3)).toEqual(noTags);
  });
});

describe('the choice of a correspondent, type or path', () => {
  const nothing = { ids: [], isEmpty: false, isNegated: false };

  it('reads every form of the address back', () => {
    for (const filters of [{ correspondent__id__in: '1,2' }, { correspondent__id__none: '1,2' }] as Record<
      string,
      string
    >[]) {
      expect(writeOneOf('correspondent', readOneOf(filters, 'correspondent').choice)).toEqual(filters);
    }
    const isnull = (value: string) =>
      writeOneOf('correspondent', readOneOf({ correspondent__isnull: value }, 'correspondent').choice);
    expect([isnull('true'), isnull('false')]).toEqual([
      { correspondent__isnull: '1' },
      { correspondent__isnull: '0' },
    ]);
  });

  it('has the entry for no value alone, and turned around it means any value', () => {
    const empty = toggleOneOf({ ids: [1, 2], isEmpty: false, isNegated: true }, null);
    expect(empty).toEqual({ ids: [], isEmpty: true, isNegated: false });
    expect(writeOneOf('storage_path', { ...empty, isNegated: true })).toEqual({ storage_path__isnull: '0' });
    expect(toggleOneOf({ ...empty, isNegated: true }, 4)).toEqual({ ...nothing, ids: [4] });
  });

  it('forgets that it is turned around when nothing is left', () => {
    expect(toggleOneOf({ ids: [1], isEmpty: false, isNegated: true }, 1)).toEqual(nothing);
  });
});

describe('the text field', () => {
  it('writes the names that the server has', () => {
    const text = { mode: 'text' as const, value: ' rent ', test: 'is' as const };
    expect(writeText(text)).toEqual({ text: 'rent' });
    Object.assign(parameters, { text: 'refused', title_search: 'refused', query: 'refused' });
    expect(writeText(text)).toEqual({ title_content: 'rent' });
    expect(writeText({ ...text, mode: 'title' })).toEqual({ title__icontains: 'rent' });
    expect([hasMode('text'), hasMode('query'), hasMode('serial')]).toEqual([true, false, true]);
    for (const name of Object.keys(parameters)) delete parameters[name];
  });

  it('shows the names of older addresses in the same way', () => {
    expect(readText({ title_content: 'rent' })?.choice).toMatchObject({ mode: 'text', value: 'rent' });
    expect(readText({ title__icontains: 'rent' })?.choice).toMatchObject({ mode: 'title', value: 'rent' });
  });

  it('keeps the source visible when similar documents also have a file type filter', () => {
    const read = readText({ mime_type: 'application/pdf', more_like_id: '13' });
    expect(read?.choice).toMatchObject({ mode: 'similar', value: '13' });
    expect(read?.names).toEqual(['more_like_id']);
  });

  it('knows each test of the serial number', () => {
    for (const filters of [
      { archive_serial_number: '7' },
      { archive_serial_number__gt: '7' },
      { archive_serial_number__lt: '7' },
    ] as Record<string, string>[]) {
      expect(writeText(readText(filters)?.choice as never)).toEqual(filters);
    }
    const read = readText({ archive_serial_number__isnull: 'false' })?.choice;
    expect(writeText(read as never)).toEqual({ archive_serial_number__isnull: '0' });
  });

  it('waits for three characters of a text, and for one digit of a number', () => {
    const ready = (mode: 'text' | 'serial', value: string) => isReady({ mode, value, test: 'is' });
    expect([ready('text', 'ab'), ready('text', 'abc'), ready('text', ''), ready('serial', '7')]).toEqual([
      false,
      true,
      true,
      true,
    ]);
  });
});

describe('the words to mark', () => {
  it('are the words of the text', () => {
    expect(wordsToMark({ text: 'water  bill a' })).toEqual(['water', 'bill']);
    expect(wordsToMark({ title_search: 'water' })).toEqual([]);
  });

  it('are the words of a query without its operators', () => {
    const query = 'water AND (bill OR "last year") created:[2020 to 2021] tag:house';
    expect(wordsToMark({ query })).toEqual(['water', 'bill', 'last', 'year']);
  });
});

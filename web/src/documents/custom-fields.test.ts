import { describe, expect, it } from 'vitest';
import { RequestError } from '../api/failure.ts';
import { atCustomFields, customIdOf, entriesOf, listWith } from './custom-fields.ts';
import type { Fields } from './save-document.ts';

const stored = [
  { field: 3, value: 'a' },
  { field: 1, value: [7, 9] },
  { field: 8, value: null },
];

describe('the custom fields of a document', () => {
  it('are fields of the form with their own names', () => {
    expect(entriesOf(stored)).toEqual({ custom_field_3: 'a', custom_field_1: [7, 9], custom_field_8: null });
    expect(customIdOf('custom_field_12')).toBe(12);
    expect(customIdOf('title')).toBeUndefined();
  });

  it('are not sent without a change of one of them', () => {
    expect(listWith(stored, {})).toBeUndefined();
    const title: Partial<Fields> = { title: 'New' };
    expect(listWith(stored, title)).toBeUndefined();
  });

  it('are sent all together, with the ones that nobody has touched', () => {
    expect(listWith(stored, { custom_field_1: [], custom_field_5: 4, custom_field_3: undefined })).toEqual([
      { field: 1, value: null },
      { field: 8, value: null },
      { field: 5, value: 4 },
    ]);
  });

  it('that are gone on the server do not come back with their removal', () => {
    expect(listWith([], { custom_field_3: undefined })).toEqual([]);
  });

  it('get the reason of the server by their place in the list', () => {
    const answer = { title: ['Too long.'], custom_fields: { 1: { non_field_errors: ['No link.'] } } };
    const { reasons } = new RequestError(400, atCustomFields(answer, stored));
    expect(reasons).toEqual({ title: 'Too long.', custom_field_1: 'No link.' });
    const whole = { custom_fields: ['This must be a list.'] };
    expect(atCustomFields(whole, stored)).toBe(whole);
    const rows = { title: ['Too long.'], custom_fields: [{}, { value: ['Required.'] }, {}] };
    expect(new RequestError(400, atCustomFields(rows, stored)).reasons).toEqual({
      title: 'Too long.',
      custom_field_1: 'Required.',
    });
    // A reason against the whole list belongs to no field.
    const none = {
      custom_fields: { non_field_errors: ['This must be a list.'], 1: { value: ['No link.'] } },
    };
    expect(new RequestError(400, atCustomFields(none, stored)).reasons).toEqual({
      custom_fields: 'This must be a list.',
      custom_field_1: 'No link.',
    });
  });
});

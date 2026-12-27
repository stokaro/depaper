import { expect, it } from 'vitest';
import { isAway, RequestError, requestDetails } from './failure.ts';

const answered = (status: number | undefined, wait?: string) =>
  new RequestError(status, undefined, new Headers(wait ? { 'Retry-After': wait } : {}));

it.each([
  // A gateway does not know what the server has done, whatever time it names.
  [502, undefined, 'away'],
  [502, '5', 'away'],
  [504, undefined, 'away'],
  [504, '5', 'away'],
  [undefined, undefined, 'away'],
  // Depaper has not begun with this request.
  [503, '5', 'busy'],
  [429, '5', 'busy'],
  [429, undefined, 'busy'],
  // Something in front of Depaper.
  [503, undefined, 'away'],
] as const)('status %s with Retry-After %s is %s', (status, wait, kind) => {
  const error = answered(status, wait);
  expect(error.kind).toBe(kind);
  expect(isAway(error)).toBe(kind === 'away');
  expect(error.wait).toBe(wait && Number(wait));
});

it.each([
  ['a text', { name: 'Too long.' }, { name: 'Too long.' }],
  ['a list', { name: ['Too long.', 'No name.'] }, { name: 'Too long. No name.' }],
  // The server sorts the reasons for a list of objects by position.
  ['a position', { filter_rules: { 1: { value: ['Too long.'] } } }, { filter_rules: 'Too long.' }],
  ['the whole list', { filter_rules: { non_field_errors: ['No list.'] } }, { filter_rules: 'No list.' }],
  ['nothing', { name: [], icon: null, owner: 3 }, {}],
])('a reason can be %s', (_, answer, reasons) => {
  expect(new RequestError(400, answer).reasons).toEqual(reasons);
});

it('error details include the path, status, and reason without URL credentials or query values', () => {
  const error = new RequestError(
    400,
    { name: 'Too long.' },
    undefined,
    'https://user:password@example.test/paperless/api/tags/5/?token=secret',
  );
  expect(requestDetails(error, 'Could not save.')).toBe('/paperless/api/tags/5/ 400\nToo long.');
});

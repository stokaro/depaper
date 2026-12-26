import { expect, it } from 'vitest';
import { isAway, RequestError } from './failure.ts';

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

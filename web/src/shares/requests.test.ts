import { expect, test, vi } from 'vitest';
import { daysLeft, daysOf, shareAddress } from './requests.ts';

vi.hoisted(() => {
  vi.stubGlobal('document', { baseURI: 'http://127.0.0.1/papers/' });
  vi.stubGlobal('location', { origin: 'http://127.0.0.1' });
});

const myself = (public_address?: string | null) => ({ settings: { public_address } }) as never;

test('the public address of the server comes first', () => {
  expect(shareAddress('abc', myself('https://archive.example.org/paperless'))).toBe(
    'https://archive.example.org/paperless/share/abc',
  );
  expect(shareAddress('abc', myself('https://archive.example.org/'))).toBe(
    'https://archive.example.org/share/abc',
  );
});

test('without it, the address is the one that the browser uses', () => {
  for (const none of [null, undefined, '']) {
    expect(shareAddress('abc', myself(none))).toBe('http://127.0.0.1/papers/share/abc');
  }
});

test('a part of a day is a day, and an ended link has none', () => {
  const now = Date.parse('2026-12-27T12:00:00Z');
  expect(daysLeft('2026-12-27T13:00:00Z', now)).toBe(1);
  expect(daysLeft('2027-01-03T12:00:00Z', now)).toBe(7);
  expect(daysLeft('2027-01-03T12:00:01Z', now)).toBe(8);
  expect(daysLeft('2026-12-27T12:00:00Z', now)).toBe(0);
  expect(daysLeft('2020-01-01T00:00:00Z', now)).toBe(0);
  expect([daysOf('7'), daysOf('never')]).toEqual([7, null]);
});

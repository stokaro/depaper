import { expect, test } from 'vitest';
import { linkOrderFrom, orderingText, withLinkOrder } from './order.ts';

const fields = ['document__title', 'created', 'expiration'] as const;
const orderOf = (address: string) => orderingText(linkOrderFrom(new URLSearchParams(address), fields));
const press = (address: string, field: (typeof fields)[number]) => {
  const now = new URLSearchParams(address);
  return withLinkOrder(now, linkOrderFrom(now, fields), field).toString();
};

test('the newest link is the first one, until the user chooses another order', () => {
  expect(orderOf('')).toBe('-created');
  expect(orderOf('sort=status&reverse=1')).toBe('-created');
  expect(orderOf('sort=document__title')).toBe('document__title');
  expect(orderOf('sort=expiration&reverse=1')).toBe('-expiration');
});

test('a press on a title turns the order around and begins at the first page', () => {
  expect(press('type=bundles&page=3', 'created')).toBe('type=bundles&sort=created');
  expect(press('sort=created', 'created')).toBe('sort=created&reverse=1');
  expect(press('sort=created&reverse=1', 'created')).toBe('sort=created');
  expect(press('sort=created&reverse=1&page=2', 'expiration')).toBe('sort=expiration');
});

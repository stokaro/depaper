import { createHmac, randomBytes } from 'node:crypto';
import { type APIRequestContext, expect, type Page } from '@playwright/test';

const basic = (name: string, password: string) =>
  `Basic ${Buffer.from(`${name}:${password}`).toString('base64')}`;

/** The headers of a request that the administrator sends to the API. */
export const headers = {
  Authorization: basic('admin', process.env.DEPAPER_TEST_PASSWORD ?? ''),
  Accept: 'application/json; version=10',
};

export interface Account {
  id: number;
  username: string;
  password: string;
}

/** The headers of a request that this user sends to the API with another program. */
export const headersOf = ({ username, password }: Account) => ({
  ...headers,
  Authorization: basic(username, password),
});

/** The letter in front matters: sometimes all random characters are digits, and the server refuses that. */
export const newPassword = () => `p${randomBytes(12).toString('hex')}`;

/** Each test has its own user, because the server keeps the preferences and the failed attempts. */
export async function newUser(request: APIRequestContext, base: string, rights: string[]): Promise<Account> {
  const username = `anna-${randomBytes(4).toString('hex')}`;
  const password = newPassword();
  const data = { username, password, first_name: 'Anna', user_permissions: rights };
  const answer = await request.post(`${base}/api/users/`, { headers, data });
  expect(answer.status()).toBe(201);
  return { id: (await answer.json()).id, username, password };
}

/** The page can have the language of the user before this one. */
export async function signIn(page: Page, { username, password }: Account): Promise<void> {
  await page.getByLabel(/^(?:User name|Benutzername)$/).fill(username);
  await page.getByLabel(/^(?:Password|Passwort)$/).fill(password);
  await page.getByRole('button', { name: /^(?:Sign in|Anmelden)$/ }).click();
}

/** The six digits that an app shows now for this secret in Base32. */
export function codeOf(secret: string): string {
  const bits = [...secret].map((letter) =>
    'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(letter).toString(2).padStart(5, '0'),
  );
  const bytes = bits.join('').match(/.{8}/g) ?? [];
  const time = Buffer.alloc(8);
  time.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000)));
  const key = Buffer.from(bytes.map((byte) => Number.parseInt(byte, 2)));
  const hash = createHmac('sha1', key).update(time).digest();
  const start = (hash.at(-1) ?? 0) & 15;
  return String((hash.readUInt32BE(start) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}

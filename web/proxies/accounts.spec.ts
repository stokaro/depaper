import { randomBytes } from 'node:crypto';
import { type APIRequestContext, type Browser, expect, type Page, test } from '@playwright/test';
import { violations } from '../e2e/violations.ts';
import { empty, mailbox, startEmpty } from './server.ts';
import { newUser, signIn } from './users.ts';

const heading = (page: Page, name: string) => page.getByRole('heading', { level: 1, name });

/** Nobody finds a mistake in the page, also not a program that reads it aloud. */
async function check(page: Page, title: string): Promise<void> {
  await expect(heading(page, title)).toBeVisible();
  expect(await violations(page)).toEqual([]);
}

/** The link in the newest mail with this subject. */
async function linkIn(request: APIRequestContext, address: string, subject: string): Promise<string> {
  const query = new URLSearchParams({ query: `to:${address} subject:"${subject}"` });
  const search = async () => (await (await request.get(`${mailbox}/search?${query}`)).json()).messages;
  await expect.poll(async () => (await search()).length, { timeout: 15_000 }).toBeGreaterThan(0);
  const [{ ID }] = await search();
  const { Text } = await (await request.get(`${mailbox}/message/${ID}`)).json();
  const link = /https?:\/\/\S+/.exec(Text)?.[0];
  if (!link) throw new Error('the mail has no link');
  return link;
}

/** Goes on to the repeated password. A button stands between the two fields, and Safari leaves buttons out. */
async function goToRepeated(page: Page): Promise<void> {
  const repeated = page.getByLabel('Repeat the password');
  const isThere = () => repeated.evaluate((field) => field === document.activeElement);
  await page.keyboard.press('Tab');
  if (!(await isThere())) await page.keyboard.press('Tab');
  await expect(repeated).toBeFocused();
}

/** Another person with the same browser. */
async function other(browser: Browser, locale = 'en-US'): Promise<Page> {
  return (await browser.newContext({ locale })).newPage();
}

test('accounts: the first visitor signs up, and gets a new password later', async ({ page, browser }) => {
  test.setTimeout(120_000);
  await startEmpty();
  const username = `anna-${randomBytes(4).toString('hex')}`;
  const email = `${username}@example.org`;
  const password = randomBytes(12).toString('hex');

  await page.goto(`${empty}/`);
  await expect(page.getByText('This archive has no account yet.')).toBeVisible();
  await check(page, 'Sign in');
  await page.getByRole('link', { name: 'Create the first account' }).click();
  await check(page, 'Create the first account');

  // A mistake is announced, and the cursor is in the field. Only the keyboard is used.
  await expect(page.getByLabel('User name')).toBeFocused();
  await page.keyboard.type(username);
  await page.keyboard.press('Tab');
  await page.keyboard.type(email);
  await page.keyboard.press('Tab');
  await page.keyboard.type('12345678');
  await goToRepeated(page);
  await page.keyboard.type('12345678');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toContainText('digits');
  await expect(page.getByLabel('Password', { exact: true })).toBeFocused();
  await expect(page.getByLabel('User name')).toHaveValue(username);
  await check(page, 'Create the first account');
  await page.keyboard.type(password);
  await goToRepeated(page);
  await page.keyboard.type(password);
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(`${empty}/dashboard`);
  await expect(page.getByRole('banner').getByRole('button', { name: username })).toBeVisible();

  // The next visitor cannot do that.
  const second = await other(browser);
  await second.goto(`${empty}/accounts/signup/`);
  await expect(second.getByText('Nobody can sign up on this server.')).toBeVisible();
  await expect(second.getByRole('textbox')).toHaveCount(0);

  // The mail came through STARTTLS with a login. Mailpit refuses all others.
  await second.goto(await linkIn(page.request, email, 'Confirm your mail address'));
  await check(second, 'Confirm your mail address');
  await second.getByRole('button', { name: 'Confirm' }).click();
  await expect(second.getByText('Your mail address is confirmed.')).toBeVisible();

  // The password is forgotten.
  await second.getByRole('link', { name: 'Get a new password' }).click();
  await check(second, 'Get a new password');
  await expect(second.getByLabel('Mail address')).toBeFocused();
  await second.keyboard.type(email);
  await second.keyboard.press('Enter');
  await check(second, 'Look into your mailbox');
  const link = await linkIn(page.request, email, 'Choose a new password');
  await second.goto(link);
  await check(second, 'Choose a new password');
  // The address bar has no secret that the history of the browser keeps.
  expect(second.url()).toMatch(/\/accounts\/password\/reset\/key\/\d+-set-password\/$/);
  const next = randomBytes(12).toString('hex');
  await expect(second.getByLabel('Password', { exact: true })).toBeFocused();
  await second.keyboard.type(next);
  await goToRepeated(second);
  await second.keyboard.type(next);
  await second.keyboard.press('Enter');
  await check(second, 'Your new password is saved');

  // The first browser is signed out, and the link worked once.
  await page.reload();
  await check(page, 'Sign in');
  await page.goto(link);
  await check(page, 'This link does not work anymore');
  await second.getByRole('link', { name: 'Go to the sign-in page' }).click();
  await signIn(second, { id: 0, username, password: next });
  await expect(second).toHaveURL(`${empty}/dashboard`);
  await second.context().close();
});

test('accounts: a typed password can be shown, and the page needs no script', async ({
  browser,
  request,
}) => {
  const base = 'http://localhost:9480';
  const user = await newUser(request, base, ['view_uisettings']);
  const page = await other(browser);
  await page.goto(`${base}/accounts/login/`);
  await page.getByLabel('User name').fill(user.username);
  const password = page.getByLabel('Password', { exact: true });
  const show = page.getByRole('button', { name: 'Show the password' });
  await password.fill(`${user.password}x`);
  await expect(password).toHaveAttribute('type', 'password');
  await expect(show).toHaveAttribute('aria-pressed', 'false');
  await show.click();
  await expect(show).toHaveAttribute('aria-pressed', 'true');
  await expect(password).toHaveAttribute('type', 'text');
  // The cursor stays at its place in the field.
  await expect(password).toBeFocused();
  await page.keyboard.press('Backspace');
  await expect(password).toHaveValue(user.password);
  await check(page, 'Sign in');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(`${base}/dashboard`);
  await page.context().close();

  const plain = await (await browser.newContext({ locale: 'en-US', javaScriptEnabled: false })).newPage();
  await plain.goto(`${base}/accounts/login/`);
  await expect(plain.getByRole('button')).toHaveCount(1);
  await signIn(plain, user);
  // The interface itself needs scripts, so only the address says that somebody is signed in.
  await expect(plain).toHaveURL(`${base}/dashboard`);
  await plain.context().close();
});

test('accounts: the pages are in German too, and fit on a phone', async ({ browser }) => {
  const page = await other(browser, 'de-DE');
  await page.setViewportSize({ width: 320, height: 640 });
  for (const [path, title] of [
    ['/accounts/signup/', 'Registrieren'],
    ['/accounts/password/reset/', 'Neues Passwort bekommen'],
    ['/accounts/password/reset/done/', 'Sehen Sie in Ihr Postfach'],
    ['/accounts/password/reset/key/1-set-password/', 'Dieser Link funktioniert nicht mehr'],
    ['/accounts/confirm-email/abc/', 'E-Mail-Adresse bestätigen'],
  ] as const) {
    await page.goto(`${empty}${path}`);
    await check(page, title);
    await expect(page.locator('html')).toHaveAttribute('lang', /^de/);
    const isTooWide = await page.evaluate(() => document.body.scrollWidth > window.innerWidth);
    expect(isTooWide, path).toBe(false);
  }
  await page.context().close();
});

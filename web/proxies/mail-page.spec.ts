import { randomBytes } from 'node:crypto';
import { expect, type Page, test } from '@playwright/test';
import { button } from './archive.ts';
import { headersOf, newUser, signIn } from './users.ts';

/**
 * The page with the mail accounts and their rules, with the real server. It has no mailbox here, so no connection
 * works. The tests of `e2e` have the details.
 */
const base = 'http://localhost:9480';
const dialog = (page: Page) => page.getByRole('dialog', { name: /mail (account|rule)$/ });
const field = (page: Page, name: string) => dialog(page).getByRole('textbox', { name, exact: true });
const row = (page: Page, name: string) => page.getByRole('row', { name: new RegExp(`^\\W*${name}\\b`) });
const newName = (start: string) => `${start}-${randomBytes(4).toString('hex')}`;
const rights = ['mailaccount', 'mailrule'].flatMap((type) =>
  ['view', 'add', 'change', 'delete'].map((action) => `${action}_${type}`),
);

test('an account and a rule come, change and go', async ({ page, request }) => {
  test.setTimeout(120_000);
  const user = await newUser(request, base, ['view_uisettings', 'view_processedmail', ...rights]);
  const headers = headersOf(user);
  const list = async (kind: string) =>
    (await (await request.get(`${base}/api/${kind}/`, { headers })).json()).results;
  await page.goto(`${base}/mail`);
  await signIn(page, user);
  await expect(page.getByText('There are no mail accounts yet.')).toBeVisible();

  const [account, rule, password] = [newName('Box'), newName('Rule'), newName('secret')];
  await button(page, 'New mail account').click();
  await field(page, 'Name').fill(account);
  // Nothing listens there.
  await field(page, 'Mail server').fill('127.0.0.1');
  await field(page, 'Port').fill('9');
  await field(page, 'User name').fill('anna@example.org');
  await field(page, 'Password').fill(password);
  await button(page, 'Test the connection').click();
  // The words of the server, and below them the advice of the page.
  const failure = dialog(page).getByText(/^Your mail provider names the server/);
  await expect(failure).toBeVisible({ timeout: 30_000 });
  await expect(dialog(page).getByText(/^Depaper cannot|^The mail server/)).toBeVisible();
  expect(await list('mail_accounts')).toEqual([]);
  await button(page, 'Create').click();
  await expect(row(page, account)).toBeVisible();

  // A change of the name alone needs no password, and nobody gets it back.
  await button(page, account).click();
  await expect(field(page, 'Password')).toHaveValue('');
  await field(page, 'Name').fill(`${account} at home`);
  await button(page, 'Save').click();
  await expect(row(page, `${account} at home`)).toBeVisible();
  const [stored] = await list('mail_accounts');
  expect(stored).toMatchObject({ imap_port: 9, username: 'anna@example.org' });
  expect(JSON.stringify(stored)).not.toContain(password);

  await button(page, 'New mail rule').click();
  await field(page, 'Name').fill(rule);
  await dialog(page).getByRole('combobox', { name: 'Mail account' }).fill(account);
  await page.getByRole('option', { name: account }).click();
  await button(page, 'Create').click();
  await expect(row(page, rule)).toBeVisible();
  const first = (await list('mail_rules'))[0];
  expect(first).toMatchObject({ account: stored.id, folder: 'INBOX', maximum_age: 30, action: 3 });

  await page.getByRole('checkbox', { name: new RegExp(`${rule}\\W* is on$`) }).press('Space');
  await expect.poll(async () => (await list('mail_rules'))[0].enabled).toBe(false);
  await page.getByRole('button', { name: new RegExp(`^Copy \\W*${rule}`) }).click();
  await button(page, 'Create').click();
  await expect(row(page, `Copy of \\W*${rule}`)).toBeVisible();

  await page.getByRole('button', { name: new RegExp(`^Processed mails of \\W*${rule}`) }).click();
  await expect(page.getByText('This rule has not taken a mail yet.')).toBeVisible();
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: new RegExp(`^Delete \\W*${account}`) }).click();
  const question = page.getByRole('alertdialog', { name: 'Delete for good?' });
  await expect(question.getByRole('listitem')).toHaveCount(2);
  await question.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(page.getByText('There are no mail accounts yet.')).toBeVisible();
  expect(await list('mail_rules')).toEqual([]);
});
